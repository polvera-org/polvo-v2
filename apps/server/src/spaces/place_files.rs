//! Makes the files of a space those of a push, only by renames and deletions. So a stop of Polvo at
//! any moment leaves each file as it was or as pushed, and never a part of one.
//!
//! Agents write in these folders. So no link on the way is followed: it could lead out of the space.

use std::ffi::CStr;
use std::os::fd::OwnedFd;
use std::path::Path;

use anyhow::{Context, Result};
use rustix::fs::{AtFlags, CWD, Dir, Mode, OFlags, mkdirat, openat, renameat, unlinkat};
use rustix::io::Errno;

use super::pushed_commits::{Change, shown};

/// A sandbox holds these folders open, so they stay when their last file goes.
const SHARED_FOLDERS: [&str; 3] = ["wiki", "tasks", "workflows"];
const FOLDER: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

/// `staged` holds the files that the push brings, each at its path, on the disk of the space. After
/// an error the files that were placed stay.
pub(super) fn place_files(space: &Path, staged: &Path, changes: &[Change]) -> Result<()> {
    let (gone, brought): (Vec<_>, Vec<_>) = changes.iter().partition(|c| c.mode == "000000");
    // A file with a new name is there twice for a moment, and never missing. But first the old one
    // goes where it is in the way: as a file in place of a folder, or the other way round, or with a
    // name that this disk takes for the same.
    let is_taken = |change: &&Change| {
        let found = space.join(&change.path).symlink_metadata();
        change.old_mode == "000000"
            && !found.is_err_and(|why| why.kind() == std::io::ErrorKind::NotFound)
    };
    let steps = match brought.iter().copied().any(|change| is_taken(&change)) {
        true => [gone, brought],
        false => [brought, gone],
    };
    let space = openat(CWD, space, FOLDER - OFlags::NOFOLLOW, Mode::empty())?;
    for change in steps.into_iter().flatten() {
        let path = &change.path;
        match change.mode.as_str() {
            "000000" => delete(&space, path),
            _ => place(&space, &staged.join(path), path),
        }
        .with_context(|| format!("failed to change {}", shown(path)))?;
    }
    Ok(())
}

fn place(space: &OwnedFd, staged: &Path, path: &str) -> rustix::io::Result<()> {
    let (folder, name) = open_parent(space, path, true)?;
    match renameat(CWD, staged, &folder, name) {
        // Git does not know of empty folders, so nobody was told of this one.
        Err(Errno::ISDIR) => {
            delete_empty(&folder, name)?;
            renameat(CWD, staged, &folder, name)
        }
        done => done,
    }
}

/// Deletes a file, and each folder that is empty then.
fn delete(space: &OwnedFd, path: &str) -> rustix::io::Result<()> {
    let (folder, name) = match open_parent(space, path, false) {
        Err(Errno::NOENT) => return Ok(()),
        opened => opened?,
    };
    match unlinkat(&folder, name, AtFlags::empty()) {
        Ok(()) | Err(Errno::NOENT) => {}
        // A repository in the space, which Git leaves there too.
        Err(Errno::ISDIR | Errno::PERM) if openat(&folder, name, FOLDER, Mode::empty()).is_ok() => {
            return Ok(());
        }
        Err(why) => return Err(why),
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
    Ok(())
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
fn delete_empty(parent: &OwnedFd, name: impl rustix::path::Arg + Copy) -> rustix::io::Result<()> {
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

    #[test]
    fn nothing_is_written_or_deleted_behind_a_link() {
        let (dir, space, staged) = space(&[], &["wiki/deep/a.md"]);
        let outside = dir.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("b.md"), "theirs").unwrap();
        fs::create_dir(space.join("wiki")).unwrap();
        symlink(&outside, space.join("wiki/deep")).unwrap();
        for change in [new("wiki/deep/a.md"), gone("wiki/deep/b.md")] {
            place_files(&space, &staged, &[change]).unwrap_err();
        }
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 1);
        assert_eq!(fs::read(outside.join("b.md")).unwrap(), b"theirs");
    }

    #[test]
    fn a_renamed_file_is_never_missing() {
        // The second file is not there, as when the disk fails.
        let (_dir, space, staged) = space(&["old/a", "old/b"], &["new/a"]);
        let changes = [gone("old/a"), gone("old/b"), new("new/a"), new("new/b")];
        place_files(&space, &staged, &changes).unwrap_err();
        for path in ["old/a", "old/b", "new/a"] {
            assert!(space.join(path).exists(), "{path}");
        }
        fs::create_dir_all(staged.join("new")).unwrap();
        fs::write(staged.join("new/a"), "a").unwrap();
        fs::write(staged.join("new/b"), "b").unwrap();
        place_files(&space, &staged, &changes).unwrap();
        assert!(!space.join("old").exists());
    }

    #[test]
    fn a_file_and_a_folder_can_take_each_others_place() {
        let (_dir, space, staged) = space(&["a", "b/c/d"], &["a/e", "b"]);
        // Git knows neither of these.
        fs::create_dir_all(space.join("b/empty/more")).unwrap();
        let changes = [gone("a"), new("a/e"), new("b"), gone("b/c/d")];
        place_files(&space, &staged, &changes).unwrap();
        assert_eq!(fs::read(space.join("a/e")).unwrap(), b"a/e");
        assert_eq!(fs::read(space.join("b")).unwrap(), b"b");
    }

    #[test]
    fn a_file_that_nobody_was_told_of_stays() {
        let (_dir, space, staged) = space(&["b/c/theirs"], &["b"]);
        place_files(&space, &staged, &[new("b")]).unwrap_err();
        assert_eq!(fs::read(space.join("b/c/theirs")).unwrap(), b"b/c/theirs");
    }
}
