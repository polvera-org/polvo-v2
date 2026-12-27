//! Makes the files of a space those of a push, only by renames and deletions. So a stop of Polvo at
//! any moment leaves each file as it was or as pushed, and never a part of one.
//!
//! Agents write in these folders. So no link on the way is followed: it could lead out of the space.

use std::ffi::CStr;
use std::fs::File;
use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::path::Path;
use std::sync::Once;

use anyhow::{Context, Result};
use rustix::fs::{
    AtFlags, CWD, Dir, FileType, Mode, OFlags, RenameFlags, mkdirat, openat, readlinkat, renameat,
    renameat_with, statat, unlinkat,
};
use rustix::io::Errno;
use rustix::path::Arg;
use sha2::{Digest, Sha256};
use tracing::warn;

use super::pushed_commits::{Change, shown};

/// A sandbox holds these folders open, so they stay when their last file goes.
const SHARED_FOLDERS: [&str; 3] = ["wiki", "tasks", "workflows"];
const FOLDER: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

/// What is at a path, as Git tells files apart.
#[derive(PartialEq)]
pub(super) enum Found {
    Nothing,
    /// A folder, or something else that is no file, here or on the way.
    NoFile,
    File {
        is_link: bool,
        runs: bool,
        content: [u8; 32],
    },
}

/// What is at the path of each change.
pub(super) fn look(root: &Path, changes: &[Change]) -> Result<Vec<Found>> {
    let root = open_root(root)?;
    let found = changes.iter().map(|change| {
        find(&root, &change.path).with_context(|| format!("failed to read {}", shown(&change.path)))
    });
    found.collect()
}

/// Whether this look found what an earlier one did. A file that the push adds or deletes can also be
/// gone: that takes nothing with it.
pub(super) fn is_as_seen(change: &Change, now: &Found, seen: &Found) -> bool {
    let may_be_gone = change.is_new() || change.is_gone();
    now == seen || (*now == Found::Nothing && may_be_gone)
}

/// `staged` holds the files that the push brings, each at its path, on the disk of the space. `seen`
/// is what `look` found. A change made since then stays, and its path is returned. After that, or
/// after an error, the files that were placed stay.
pub(super) fn place_files<'a>(
    space: &Path,
    staged: &Path,
    changes: &'a [Change],
    seen: &[Found],
) -> Result<Option<&'a str>> {
    let once = Once::new();
    let warn_no_swap = || {
        once.call_once(|| {
            warn!(space = %space.display(), "the disk of this space cannot swap two files in one step, so a push can write over what an agent saves in the same instant");
        });
    };
    let space = open_root(space)?;
    let (gone, brought): (Vec<_>, Vec<_>) =
        changes.iter().zip(seen).partition(|(c, _)| c.is_gone());
    // A file with a new name is there twice for a moment, and never missing. But first the old one
    // goes where it is in the way: as a file or a link in place of a folder, or the other way round,
    // or with a name that this disk takes for the same.
    let is_taken = |(change, _): &(&Change, &Found)| {
        change.is_new() && !matches!(find(&space, &change.path), Ok(Found::Nothing))
    };
    let steps = match brought.iter().any(is_taken) {
        true => [gone, brought],
        false => [brought, gone],
    };
    for (change, seen) in steps.into_iter().flatten() {
        let path = &change.path;
        let is_done = match change.is_gone() {
            true => delete(&space, &staged.with_file_name("deleted"), path, seen),
            false => place(&space, &staged.join(path), change, seen, &warn_no_swap),
        }
        .with_context(|| format!("failed to change {}", shown(path)))?;
        if !is_done {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

/// Returns false when something else than `seen` is there, which then stays.
fn place(
    space: &OwnedFd,
    staged: &Path,
    change: &Change,
    seen: &Found,
    warn_no_swap: &impl Fn(),
) -> io::Result<bool> {
    let (folder, name) = open_parent(space, &change.path, true)?;
    let is_file = matches!(seen, Found::File { .. });
    if change.is_new() || !is_file {
        let mut placed = rename_to_free_name(staged, &folder, name);
        // Git does not know of empty folders, so nobody was told of this one.
        if placed == Err(Errno::EXIST) && find_in(&folder, name)? == Found::NoFile {
            delete_empty(&folder, name)?;
            placed = rename_to_free_name(staged, &folder, name);
        }
        match placed {
            Ok(()) => return Ok(true),
            Err(Errno::EXIST) => {}
            Err(why) => return Err(why.into()),
        }
    }
    if !is_file || find_in(&folder, name)? != *seen {
        return Ok(false);
    }
    exchange(staged, &folder, name, seen, warn_no_swap)
}

/// The two files change places in one step. So a change made since the last look comes out here, and
/// goes back: it is not written over. When there is one more by then, the last one counts.
fn exchange(
    staged: &Path,
    folder: &OwnedFd,
    name: &str,
    seen: &Found,
    warn_no_swap: &impl Fn(),
) -> io::Result<bool> {
    let pushed = find_in(CWD, staged)?;
    let swap = || renameat_with(CWD, staged, folder, name, RenameFlags::EXCHANGE);
    match swap() {
        Err(why) if is_unknown(why) => {
            warn_no_swap();
            renameat(CWD, staged, folder, name)?;
            return Ok(true);
        }
        Err(Errno::NOENT) => return Ok(false),
        swapped => swapped?,
    }
    let came_out = |expected: &Found| find_in(CWD, staged).is_ok_and(|out| out == *expected);
    if came_out(seen) {
        return Ok(true);
    }
    match swap() {
        Err(Errno::NOENT) => return Ok(false),
        back => back?,
    }
    if !came_out(&pushed) {
        swap()?;
    }
    Ok(false)
}

/// Deletes a file, and each folder that is empty then. Returns false when something else than `seen`
/// is there, which then stays.
fn delete(space: &OwnedFd, aside: &Path, path: &str, seen: &Found) -> io::Result<bool> {
    // A repository in the space, which Git leaves there too.
    if *seen == Found::NoFile {
        return Ok(true);
    }
    let (folder, name) = match open_parent(space, path, false) {
        Err(Errno::NOENT) => return Ok(true),
        opened => opened?,
    };
    match find_in(&folder, name)? {
        Found::Nothing => {}
        now if now == *seen && take_out(&folder, name, aside, seen)? => {}
        _ => return Ok(false),
    }
    let mut inside = path;
    while let Some((folder, _)) = inside.rsplit_once('/')
        && !SHARED_FOLDERS.contains(&folder)
    {
        let (above, name) = open_parent(space, folder, false)?;
        if unlinkat(&above, name, AtFlags::REMOVEDIR).is_err() {
            break;
        }
        inside = folder;
    }
    Ok(true)
}

/// Deletes the file at `aside`, where nobody changes it any more. A change made since the last look
/// goes back.
fn take_out(folder: &OwnedFd, name: &str, aside: &Path, seen: &Found) -> io::Result<bool> {
    match renameat(folder, name, CWD, aside) {
        Err(Errno::NOENT) => return Ok(true),
        moved => moved?,
    }
    if find_in(CWD, aside).is_ok_and(|out| out == *seen) {
        // At once: two names of one file cannot be moved to the same place.
        unlinkat(CWD, aside, AtFlags::empty())?;
        return Ok(true);
    }
    match rename_to_free_name(aside, folder, name) {
        // Written once more since then, and the last one counts.
        Ok(()) | Err(Errno::EXIST) => Ok(false),
        Err(why) => Err(why.into()),
    }
}

/// Fails with `EXIST` when something has that name.
fn rename_to_free_name(from: &Path, folder: &OwnedFd, name: &str) -> rustix::io::Result<()> {
    match renameat_with(CWD, from, folder, name, RenameFlags::NOREPLACE) {
        Err(why) if is_unknown(why) => match statat(folder, name, AtFlags::SYMLINK_NOFOLLOW) {
            Err(Errno::NOENT) => renameat(CWD, from, folder, name),
            Err(why) => Err(why),
            Ok(_) => Err(Errno::EXIST),
        },
        done => done,
    }
}

/// Some disks, such as a network share, only know the plain rename. There the look right before it
/// has to do.
fn is_unknown(why: Errno) -> bool {
    [Errno::INVAL, Errno::NOSYS, Errno::NOTSUP, Errno::OPNOTSUPP].contains(&why)
}

fn find(root: &OwnedFd, path: &str) -> io::Result<Found> {
    match open_parent(root, path, false) {
        Ok((folder, name)) => find_in(&folder, name),
        Err(Errno::NOENT) => Ok(Found::Nothing),
        Err(Errno::NOTDIR | Errno::LOOP) => Ok(Found::NoFile),
        Err(why) => Err(why.into()),
    }
}

fn find_in(folder: impl AsFd, name: impl Arg + Copy) -> io::Result<Found> {
    let about = match statat(&folder, name, AtFlags::SYMLINK_NOFOLLOW) {
        Err(Errno::NOENT) => return Ok(Found::Nothing),
        about => about?,
    };
    let kind = FileType::from_raw_mode(about.st_mode);
    let mut content = Sha256::new();
    match kind {
        FileType::Symlink => content.update(readlinkat(&folder, name, Vec::new())?.as_bytes()),
        FileType::RegularFile => {
            // It can be another kind by now, and a pipe would let this wait for ever.
            let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
            let mut file = File::from(openat(&folder, name, flags, Mode::empty())?);
            io::copy(&mut file, &mut content)?;
        }
        _ => return Ok(Found::NoFile),
    }
    Ok(Found::File {
        is_link: kind == FileType::Symlink,
        runs: Mode::from_raw_mode(about.st_mode).contains(Mode::XUSR),
        content: content.finalize().into(),
    })
}

fn open_root(root: &Path) -> rustix::io::Result<OwnedFd> {
    openat(CWD, root, FOLDER - OFlags::NOFOLLOW, Mode::empty())
}

/// The folder that `path` is in, and its name there.
fn open_parent<'a>(
    space: &OwnedFd,
    path: &'a str,
    make: bool,
) -> rustix::io::Result<(OwnedFd, &'a str)> {
    let mut parts = path.split('/');
    let name = parts.next_back().unwrap_or(path);
    let mut folder = openat(space, ".", FOLDER, Mode::empty())?;
    for part in parts {
        if make {
            match mkdirat(&folder, part, Mode::from_raw_mode(0o777)) {
                Ok(()) | Err(Errno::EXIST) => {}
                Err(why) => return Err(why),
            }
        }
        folder = openat(&folder, part, FOLDER, Mode::empty())?;
    }
    Ok((folder, name))
}

/// Deletes a folder with the folders in it. It fails at the first file.
fn delete_empty(parent: &OwnedFd, name: impl Arg + Copy) -> rustix::io::Result<()> {
    let folder = openat(parent, name, FOLDER, Mode::empty())?;
    for entry in Dir::read_from(&folder)? {
        let entry = entry?;
        let inside: &CStr = entry.file_name();
        if inside != c"." && inside != c".." {
            delete_empty(&folder, inside)?;
        }
    }
    unlinkat(parent, name, AtFlags::REMOVEDIR)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;

    use tempfile::TempDir;

    use super::*;

    /// A space with `old` files, and what a push brings. Each file holds its own path.
    fn space(old: &[&str], brought: &[&str]) -> (TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (space, staged) = (dir.path().join("space"), dir.path().join("staged"));
        for (root, paths) in [(&space, old), (&staged, brought)] {
            fs::create_dir(root).unwrap();
            for path in paths {
                fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
                fs::write(root.join(path), path).unwrap();
            }
        }
        (dir, space, staged)
    }

    fn change(old_mode: &str, mode: &str, path: &str) -> Change {
        let [old_mode, mode, path] = [old_mode, mode, path].map(str::to_string);
        Change {
            old_mode,
            mode,
            path,
        }
    }

    fn new(path: &str) -> Change {
        change("000000", "100644", path)
    }

    fn gone(path: &str) -> Change {
        change("100644", "000000", path)
    }

    /// Fails also when a file was changed since the look.
    fn put(space: &Path, staged: &Path, changes: &[Change]) -> Result<()> {
        let seen = look(space, changes)?;
        let changed = place_files(space, staged, changes, &seen)?;
        anyhow::ensure!(changed.is_none(), "{changed:?} was changed");
        Ok(())
    }

    #[test]
    fn an_edit_that_is_found_between_two_files_stays() {
        for edited in [change("100644", "100644", "b"), gone("b"), new("c")] {
            let (_dir, space, staged) = space(&["a", "b"], &["a", "b", "c", "d"]);
            fs::write(staged.join("a"), "pushed").unwrap();
            let path = space.join(&edited.path);
            let changes = [change("100644", "100644", "a"), edited, new("d")];
            let seen = look(&space, &changes).unwrap();
            fs::write(&path, "x").unwrap();
            let found = place_files(&space, &staged, &changes, &seen).unwrap();
            assert_eq!(found, Some(&*changes[1].path));
            assert_eq!(fs::read(&path).unwrap(), b"x");
            assert_eq!(fs::read(space.join("a")).unwrap(), b"pushed");
        }
    }

    /// No look is late enough: these edits come after the last one.
    #[test]
    fn an_edit_in_the_instant_of_the_rename_stays() {
        let (_dir, root, staged) = space(&["a", "b"], &["a"]);
        let seen = look(&root, &[gone("a"), gone("b")]).unwrap();
        let folder = open_root(&root).unwrap();
        for name in ["a", "b"] {
            fs::write(root.join(name), "x").unwrap();
        }
        assert!(!exchange(&staged.join("a"), &folder, "a", &seen[0], &|| ()).unwrap());
        let aside = staged.join("aside");
        assert!(!take_out(&folder, "b", &aside, &seen[1]).unwrap());
        for name in ["a", "b"] {
            assert_eq!(fs::read(root.join(name)).unwrap(), b"x");
        }
        assert_eq!(fs::read(staged.join("a")).unwrap(), b"a");
    }

    #[test]
    fn two_names_of_one_file_are_both_deleted() {
        let (_dir, space, staged) = space(&["a"], &[]);
        fs::hard_link(space.join("a"), space.join("b")).unwrap();
        put(&space, &staged, &[gone("a"), gone("b")]).unwrap();
        assert_eq!(fs::read_dir(&space).unwrap().count(), 0);
    }

    #[test]
    fn nothing_is_written_or_deleted_behind_a_link() {
        let (dir, space, staged) = space(&[], &["wiki/deep/a.md"]);
        let outside = dir.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("b.md"), "theirs").unwrap();
        fs::create_dir(space.join("wiki")).unwrap();
        symlink(&outside, space.join("wiki/deep")).unwrap();
        put(&space, &staged, &[new("wiki/deep/a.md")]).unwrap_err();
        put(&space, &staged, &[gone("wiki/deep/b.md")]).unwrap();
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 1);
        assert_eq!(fs::read(outside.join("b.md")).unwrap(), b"theirs");
    }

    #[test]
    fn a_renamed_file_is_never_missing() {
        // The second file is not there, as when the disk fails.
        let (_dir, space, staged) = space(&["old/a", "old/b"], &["new/a"]);
        let changes = [gone("old/a"), gone("old/b"), new("new/a"), new("new/b")];
        put(&space, &staged, &changes).unwrap_err();
        for path in ["old/a", "old/b", "new/a"] {
            assert!(space.join(path).exists(), "{path}");
        }
        fs::create_dir_all(staged.join("new")).unwrap();
        fs::write(staged.join("new/a"), "a").unwrap();
        fs::write(staged.join("new/b"), "b").unwrap();
        put(&space, &staged, &changes).unwrap();
        assert!(!space.join("old").exists());
    }

    #[test]
    fn a_file_and_a_folder_can_take_each_others_place() {
        let (_dir, space, staged) = space(&["a", "b/c/d"], &["a/e", "b"]);
        // Git knows neither of these.
        fs::create_dir_all(space.join("b/empty/more")).unwrap();
        let changes = [gone("a"), new("a/e"), new("b"), gone("b/c/d")];
        put(&space, &staged, &changes).unwrap();
        assert_eq!(fs::read(space.join("a/e")).unwrap(), b"a/e");
        assert_eq!(fs::read(space.join("b")).unwrap(), b"b");
    }

    #[test]
    fn a_file_that_nobody_was_told_of_stays() {
        let (_dir, space, staged) = space(&["b/c/theirs"], &["b"]);
        put(&space, &staged, &[new("b")]).unwrap_err();
        assert_eq!(fs::read(space.join("b/c/theirs")).unwrap(), b"b/c/theirs");
    }
}
