//! What a push brings, read in its trial, and why it is refused for that. The client chose all of
//! it, and a few folders that repeat one another stand for any number of paths. So nothing is read
//! into memory before `refuse_too_much` has counted it.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::ops::ControlFlow;
use std::path::Path;
use std::process::Stdio;

use anyhow::{Result, anyhow};

use super::fs::SPACE_FOLDERS;
use super::git::git_each;

/// How many files and folders one commit may hold, and how many objects a push may bring. A space
/// in daily use was measured at under a thousand.
pub(super) const MAX_ENTRIES: usize = 100_000;
/// Each commit is read by itself, so without a limit a small push keeps the hub busy for hours.
const MAX_COMMITS: usize = 100;
/// Git holds every changed path once for each commit that a merge joins, about 7 MB for each with
/// `MAX_ENTRIES` paths. A merge joins two, and hardly anyone joins more than a few by hand.
const MAX_PARENTS: usize = 16;
/// What each disk takes as one name.
const MAX_NAME_BYTES: usize = 255;
/// A Mac takes 1024 together with the folder of the space.
const MAX_PATH_BYTES: usize = 500;
/// What a push may write into the space. A small upload can unpack to very much.
const MAX_FILES_BYTES: u64 = 500 * 1024 * 1024;

/// Whether a push may not change this path: what an agent may reach, the network switch, the file
/// that has Git change or run something for other files, and the one that keeps what agents write
/// out of the commits. `path` is in small letters, because some disks do not tell `Agent.yaml` from
/// `agent.yaml`.
fn only_the_hub_changes(path: &str) -> bool {
    matches!(
        path.split('/').collect::<Vec<_>>().as_slice(),
        [.., ".gitattributes" | ".gitignore"]
            | ["agents", _, "agent.yaml" | "soul.md"]
            | ["space.yaml"]
    )
}

/// Whether Polvo needs a folder here: with a file in its place, turns or new projects and agents
/// fail. `path` is in small letters.
fn is_place_of_a_folder(path: &str) -> bool {
    match path.split('/').collect::<Vec<_>>().as_slice() {
        [folder] if SPACE_FOLDERS.contains(folder) => true,
        ["agents", _] => true,
        // `kind_of` and `unit_of` in `proposals/save_files.rs` know the same five.
        [
            "agents",
            _,
            "memory" | "log" | "skills" | "drafts" | "deliverables",
        ] => true,
        [.., ".polvo-tmp"] => true,
        _ => false,
    }
}

pub(super) struct Change {
    /// `000000` for a file that is new.
    pub old_mode: String,
    /// `000000` for a file that is gone.
    pub mode: String,
    pub path: String,
}

impl Change {
    pub fn is_new(&self) -> bool {
        self.old_mode == "000000"
    }

    pub fn is_gone(&self) -> bool {
        self.mode == "000000"
    }
}

/// What the push changes from `base` to `pushed`, or why it is refused. `objects` is how many the
/// client says it sent.
pub(super) fn read_push(
    trial: &Path,
    base: &str,
    pushed: &str,
    objects: usize,
) -> Result<Result<Vec<Change>, String>> {
    let mut commits = Vec::new();
    let new = format!("{base}..{pushed}");
    let list = ["rev-list", "--parents", &new];
    // `<commit> <parent> <parent> …`, cut off when it is very long.
    let too_many = git_each(trial, &list, Stdio::null(), b'\n', |line| {
        let mut ids = line.split(' ');
        commits.extend(ids.next().map(str::to_string));
        if ids.count() > MAX_PARENTS {
            return ControlFlow::Break(format!(
                "A commit of the push joins more than {MAX_PARENTS} others. Merge fewer at once."
            ));
        }
        if commits.len() > MAX_COMMITS {
            return ControlFlow::Break(format!(
                "The push has more than {MAX_COMMITS} commits. Push a part of them first: git push origin HEAD~{MAX_COMMITS}:main"
            ));
        }
        ControlFlow::Continue(())
    })?;
    if let Some(reason) = too_many {
        return Ok(Err(reason));
    }
    for commit in &commits {
        if let Some(reason) = refuse_too_much(trial, commit)? {
            return Ok(Err(reason));
        }
    }
    if let Some(reason) = refuse_what_was_not_sent(trial, base, &new, objects)? {
        return Ok(Err(reason));
    }

    // Also what a later commit of the push takes back: the history keeps it.
    let refused = each_change(trial, &commits.join("\n"), |change| {
        refuse_change(&change).map_or(ControlFlow::Continue(()), ControlFlow::Break)
    })?;
    if let Some(reason) = refused {
        return Ok(Err(reason));
    }
    let mut all = Vec::new();
    let refused = each_change(trial, &format!("{pushed} {base}"), |change| {
        if let Some(reason) = refuse_change(&change) {
            return ControlFlow::Break(reason);
        }
        all.push(change);
        ControlFlow::Continue(())
    })?;
    if let Some(reason) = refused {
        return Ok(Err(reason));
    }
    Ok(match refuse_the_result(trial, base, pushed, &all)? {
        Some(reason) => Err(reason),
        None => Ok(all),
    })
}

/// Counts what a commit holds, and stops at the limit. Folders count too: Git would walk through
/// any number of them without a word.
fn refuse_too_much(trial: &Path, commit: &str) -> Result<Option<String>> {
    let list = [
        "ls-tree",
        "-r",
        "-t",
        "-z",
        "--name-only",
        "--full-tree",
        commit,
    ];
    let mut count = 0;
    git_each(trial, &list, Stdio::null(), b'\0', |path| {
        count += 1;
        if count > MAX_ENTRIES {
            return ControlFlow::Break(format!(
                "A commit of the push holds more than {MAX_ENTRIES} files and folders. What the hub has in this space counts too: delete some there and pull, or push fewer. To leave some out here: git reset --soft origin/main, then commit without them."
            ));
        }
        let name = path.rsplit('/').next().unwrap_or(path);
        if path.len() > MAX_PATH_BYTES || name.len() > MAX_NAME_BYTES {
            let path = shown(path);
            return ControlFlow::Break(format!(
                "This path is too long for some disks: {path}. If it is on the hub already, rename it there. A name can have {MAX_NAME_BYTES} bytes, and a path {MAX_PATH_BYTES}."
            ));
        }
        ControlFlow::Continue(())
    })
}

/// Git takes a push that names what the hub has and the client did not send, and what is on `main`
/// can be fetched. So everything that the new commits need was sent, or is on `main` already.
/// `git` itself never leaves out anything else.
fn refuse_what_was_not_sent(
    trial: &Path,
    base: &str,
    new: &str,
    objects: usize,
) -> Result<Option<String>> {
    let mut packed = Vec::new();
    for file in std::fs::read_dir(trial.join(".git/objects/pack"))? {
        let file = file?.path();
        if file.extension().is_some_and(|kind| kind == "idx") {
            // `<place in the pack> <id> (<checksum>)`
            git_each::<()>(trial, &["show-index"], File::open(file)?, b'\n', |line| {
                let mut words = line.split(' ');
                if let (Some(Ok(place)), Some(id)) =
                    (words.next().map(str::parse::<u64>), words.next())
                {
                    packed.push((place, id.to_string()));
                }
                ControlFlow::Continue(())
            })?;
        }
    }
    // What was sent can be written as a difference from something that the hub has. Git puts that
    // at the end of the pack.
    packed.sort_unstable();
    let mut ids = packed.into_iter().map(|(_, id)| id);
    let sent: HashSet<String> = ids.by_ref().take(objects).collect();
    let mut needed: HashSet<String> = ids.collect();
    let list = ["rev-list", "--objects", "--no-object-names", new];
    git_each::<()>(trial, &list, Stdio::null(), b'\n', |id| {
        if !sent.contains(id) {
            needed.insert(id.to_string());
        }
        ControlFlow::Continue(())
    })?;
    // The last commit has nearly always all of it, and all of `main` takes longer with each commit.
    for commits in ["--no-walk", "--do-walk"] {
        if needed.is_empty() {
            break;
        }
        let list = ["rev-list", "--objects", "--no-object-names", commits, base];
        git_each(trial, &list, Stdio::null(), b'\n', |id| {
            needed.remove(id);
            match needed.is_empty() {
                true => ControlFlow::Break(()),
                false => ControlFlow::Continue(()),
            }
        })?;
    }
    Ok(needed.iter().next().map(|id| {
        format!("The push needs {id}, which it does not bring and which is not on main of the hub.")
    }))
}

/// Gives `take` what each commit of `list` changes, one commit on a line. A line can name the commit
/// to compare with. A merge changes only what is as in none of the commits it joins.
fn each_change(
    trial: &Path,
    list: &str,
    mut take: impl FnMut(Change) -> ControlFlow<String>,
) -> Result<Option<String>> {
    let file = trial.join("commits");
    std::fs::write(&file, format!("{list}\n"))?;
    let options = [
        "diff-tree",
        "--stdin",
        "-r",
        "-c",
        "--root",
        "--raw",
        "-z",
        "--no-renames",
        "--no-commit-id",
        "--ignore-submodules=none",
    ];
    // `:<old mode> <new mode> <ids and a letter>`, with a colon and an old mode for each commit
    // that a merge joins, and then the path.
    let mut modes = None;
    let mut unread = None;
    let refused = git_each(trial, &options, File::open(&file)?, b'\0', |part| {
        let Some((old_mode, mode)) = modes.take() else {
            let about = part.trim_start_matches(':');
            let joined = part.len() - about.len();
            let mut words = about.split(' ').map(str::to_string);
            modes = words.next().zip(words.nth(joined.saturating_sub(1)));
            if modes.is_none() {
                unread = Some(part.to_string());
                return ControlFlow::Break(String::new());
            }
            return ControlFlow::Continue(());
        };
        let path = part.to_string();
        take(Change {
            old_mode,
            mode,
            path,
        })
    })?;
    match unread {
        Some(part) => Err(anyhow!("git diff-tree wrote {part:?}")),
        None => Ok(refused),
    }
}

fn refuse_change(change: &Change) -> Option<String> {
    let path = shown(&change.path);
    // `git_each` puts this where a name is not UTF-8.
    if change.path.contains(char::REPLACEMENT_CHARACTER) {
        return Some(format!(
            "The name {path} is not UTF-8, and some disks do not take it. Give it another name. If it is on the hub already, rename it there."
        ));
    }
    if matches!(change.mode.as_str(), "120000" | "160000") {
        return Some(format!(
            "A push cannot bring a link or a submodule, in any of its commits: {path}. To leave it out: git reset --soft origin/main, then commit without it."
        ));
    }
    let place = folded(&change.path);
    // A file that is there already may go.
    let blocks_a_folder = !change.is_gone() && is_place_of_a_folder(&place);
    if blocks_a_folder || only_the_hub_changes(&place) {
        return Some(format!(
            "A push cannot change {path}, in any of its commits. Change it on the hub. To leave it out here: git reset --soft origin/main, then commit without it."
        ));
    }
    None
}

/// Refuses for what the files would be after the push.
fn refuse_the_result(
    trial: &Path,
    base: &str,
    pushed: &str,
    all: &[Change],
) -> Result<Option<String>> {
    let (before, after) = (Tree::read(trial, base)?, Tree::read(trial, pushed)?);
    for change in all.iter().filter(|change| !change.is_gone()) {
        if let ["agents", agent, _, ..] = change.path.split('/').collect::<Vec<_>>().as_slice()
            && !before
                .sizes
                .contains_key(&format!("agents/{agent}/agent.yaml"))
        {
            let agent = shown(agent);
            return Ok(Some(format!(
                "There is no agent {agent} on the hub, and a push cannot add one. Add it on the hub."
            )));
        }
    }
    let twins = after.names_that_differ_only_in_case();
    let old_twins = before.names_that_differ_only_in_case();
    if let Some(name) = twins.difference(&old_twins).next() {
        let name = shown(name);
        return Ok(Some(format!(
            "{name} differs from another name only in small and capital letters, and some disks take both for one file. Give it another name."
        )));
    }
    let sizes = all
        .iter()
        .filter_map(|change| after.sizes.get(&change.path));
    if sizes.fold(0, |sum, size| size.saturating_add(sum)) > MAX_FILES_BYTES {
        let limit = MAX_FILES_BYTES >> 20;
        return Ok(Some(format!(
            "The changed files are larger than {limit} MB together. Push less at once."
        )));
    }
    Ok(None)
}

/// The files of a commit, with their sizes, and its folders.
struct Tree {
    sizes: HashMap<String, u64>,
}

impl Tree {
    fn read(repo: &Path, commit: &str) -> Result<Self> {
        let list = ["ls-tree", "-r", "-t", "-l", "-z", "--full-tree", commit];
        let mut sizes = HashMap::new();
        // `<mode> <type> <id> <size>\t<path>`; only a file has a size.
        git_each::<()>(repo, &list, Stdio::null(), b'\0', |line| {
            if let Some((about, path)) = line.split_once('\t') {
                let size = about.rsplit(' ').next().and_then(|size| size.parse().ok());
                sizes.insert(path.to_string(), size.unwrap_or(0));
            }
            ControlFlow::Continue(())
        })?;
        Ok(Self { sizes })
    }

    fn names_that_differ_only_in_case(&self) -> BTreeSet<&str> {
        let mut spelled: HashMap<String, BTreeSet<&str>> = HashMap::new();
        for path in self.sizes.keys() {
            spelled.entry(folded(path)).or_default().insert(path);
        }
        let twins = spelled.into_values().filter(|names| names.len() > 1);
        twins.flatten().collect()
    }
}

/// First to capital letters, because some small letters have the same capital one: `ſ` and `s`.
fn folded(path: &str) -> String {
    path.to_uppercase().to_lowercase()
}

/// A path as it can stand in a sentence on a terminal. No disk takes a longer one, so only a path
/// that a client made up is cut off.
pub(super) fn shown(path: &str) -> String {
    path.chars()
        .take(4096)
        .flat_map(char::escape_debug)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spaces::schema::bootstrap_space;

    /// So that a folder which a new space gets later is not forgotten here.
    #[test]
    fn no_file_can_take_the_place_of_a_folder_of_a_new_space() {
        let dir = tempfile::tempdir().unwrap();
        bootstrap_space(dir.path(), "New").unwrap();
        let mut open = Vec::new();
        let mut folders = vec![dir.path().to_path_buf()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if !path.is_dir() || path.ends_with(".git") {
                    continue;
                }
                let name = path.strip_prefix(dir.path()).unwrap().to_str().unwrap();
                if !is_place_of_a_folder(name) {
                    open.push(name.to_string());
                }
                folders.push(path);
            }
        }
        // A skill is content: a push may also delete it.
        assert_eq!(open, ["skills/starter"]);
    }
}
