//! A push from an arm into a space. The hub never merges: a push continues from the hub's last
//! commit, or it is refused before a file changes.
//!
//! The push is first made to a trial, a repository without files that borrows the commits of the
//! space. What it brings is read there. Only then is the same request made to the space.

use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use tracing::info;

use super::git::{
    GitRequest, checkpoint_space, git_run, git_run_with, is_git_operation_in_progress,
    lock_for_repo, serve_git,
};
use super::lock::lock_agent_files;

/// What a push may write into the space. A small upload can unpack to very much.
const MAX_FILES_BYTES: u64 = 500 * 1024 * 1024;
/// A sandbox holds these folders open, so they stay when their last file goes.
const SHARED_FOLDERS: [&str; 3] = ["wiki", "tasks", "workflows"];
const UNFINISHED: &str = "A merge or a rebase is unfinished in the folder of this space. Finish it on the hub, then push again.";

/// Holds what has arrived of each push. Only a push that a stop of Polvo cut off leaves something.
pub fn pushes_folder(data_dir: &Path) -> PathBuf {
    data_dir.join("pushes")
}

/// Whether a push may not change this path: what an agent may reach, the network switch, and the
/// file that has Git change or run something for other files. `path` is in small letters, because
/// some disks do not tell `Agent.yaml` from `agent.yaml`.
fn only_the_hub_changes(path: &str) -> bool {
    match path.split('/').collect::<Vec<_>>().as_slice() {
        [.., ".gitattributes"] => true,
        ["agents", _, "agent.yaml" | "soul.md"] => true,
        // These are folders: a file in their place would stop every turn.
        ["space.yaml" | "agents" | "skills" | "wiki" | "tasks" | "workflows"] => true,
        _ => false,
    }
}

/// Commits all that is uncommitted in the space, so that a push finds the last commit and the
/// files the same. `Some` says why no push can be taken now.
pub fn commit_before_push(space: &Path) -> Result<Option<&'static str>> {
    if is_git_operation_in_progress(space) {
        return Ok(Some(UNFINISHED));
    }
    let _files = lock_agent_files(space);
    checkpoint_space(space, "polvo", "Save everything before a push", None)?;
    Ok(None)
}

/// Makes the push whose request is in the file `request`, and returns the answer for `git` as a CGI
/// program writes it. `trial` is an empty folder that no agent can reach.
pub fn take_push(space: &Path, request: &Path, trial: &Path) -> Result<Vec<u8>> {
    let init = [
        "init",
        "--quiet",
        "--bare",
        "--template=",
        "--initial-branch=main",
        ".git",
    ];
    git_run(trial, &init)?;
    // Git finds here what the trial does not have itself.
    let objects = space.join(".git/objects").canonicalize()?;
    let info = trial.join(".git/objects/info");
    std::fs::create_dir_all(&info)?;
    std::fs::write(
        info.join("alternates"),
        [objects.as_os_str().as_bytes(), b"\n"].concat(),
    )?;
    let base = main_of(space)?;
    git_run(trial, &["update-ref", "refs/heads/main", &base])?;
    let answer = receive(trial, request)?;
    let pushed = main_of(trial)?;
    if pushed == base {
        // Git refused it, or `git` only asked whether it may push.
        return Ok(answer);
    }
    let changes = changes(trial, &format!("{pushed} {base}\n"))?;
    if let Some(reason) = refuse_what_it_brings(trial, &base, &pushed, &changes)? {
        return Ok(refusal(&reason));
    }

    let _files = lock_agent_files(space);
    let lock = lock_for_repo(space);
    let _commits = lock.lock().expect("git repo lock poisoned");
    if let Some(reason) = refuse_for_the_files(space, &changes)? {
        return Ok(refusal(&reason));
    }
    // Git removes a folder with its last file, but not a folder with another one in it.
    let kept = SHARED_FOLDERS.map(|folder| space.join(folder).join(".polvo-tmp"));
    for folder in &kept {
        let _ = std::fs::create_dir_all(folder);
    }
    let answer = receive(space, request);
    for folder in &kept {
        let _ = std::fs::remove_dir(folder);
    }
    if main_of(space)? == pushed {
        info!(space = %space.display(), from = base, to = pushed, "took a push");
    }
    answer
}

fn main_of(repo: &Path) -> Result<String> {
    let id = git_run(repo, &["rev-parse", "--verify", "refs/heads/main"])?;
    Ok(id.trim().to_string())
}

/// Lets Git take the push into one repository, under the settings of `serve_git`.
fn receive(repo: &Path, request: &Path) -> Result<Vec<u8>> {
    if starts_from_another_commit(request, &main_of(repo)?)? {
        return Ok(refusal(
            "The hub has a newer commit. Pull first, then push again.",
        ));
    }
    let length = std::fs::metadata(request)?.len();
    let output = serve_git(repo, &GitRequest::Push { length })
        .stdin(File::open(request)?)
        .output()
        .context("failed to start git")?;
    // It fails also when it refused the push, and then the answer says why.
    if output.stdout.is_empty() {
        let errors = String::from_utf8_lossy(&output.stderr);
        bail!("git http-backend gave no answer: {}", errors.trim());
    }
    Ok(output.stdout)
}

/// Git refuses this too, but its sentence does not say what to do. A request starts with
/// `<length><old commit> <new commit> <branch>\0`.
fn starts_from_another_commit(request: &Path, main: &str) -> Result<bool> {
    let mut start = Vec::new();
    File::open(request)?.take(256).read_to_end(&mut start)?;
    let start = String::from_utf8_lossy(&start);
    let line = start.split('\0').next().unwrap_or_default();
    let mut words = line.get(4..).unwrap_or_default().split(' ');
    let (old, branch) = (words.next(), words.nth(1));
    Ok(branch == Some("refs/heads/main") && old != Some(main))
}

struct Change {
    /// `000000` for a file that is new.
    old_mode: String,
    /// `000000` for a file that is gone.
    mode: String,
    path: String,
}

/// What each commit of `list` changes, one commit on a line. A line can name the commit to compare
/// with. A merge changes only what is as in none of the commits it joins.
fn changes(trial: &Path, list: &str) -> Result<Vec<Change>> {
    let file = trial.join("commits");
    std::fs::write(&file, list)?;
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
    let output = git_run_with(trial, &options, File::open(&file)?)?;
    let mut changes = Vec::new();
    let mut parts = output.split_terminator('\0');
    // `:<old mode> <new mode> <ids and a letter>`, with a colon and an old mode for each commit
    // that a merge joins, and then the path.
    while let (Some(about), Some(path)) = (parts.next(), parts.next()) {
        let modes = about.trim_start_matches(':');
        let joined = about.len() - modes.len();
        let mut modes = modes.split(' ').map(str::to_string);
        let (Some(old_mode), Some(mode)) = (modes.next(), modes.nth(joined.saturating_sub(1)))
        else {
            bail!("git diff-tree wrote {about:?}");
        };
        let path = path.to_string();
        changes.push(Change {
            old_mode,
            mode,
            path,
        });
    }
    Ok(changes)
}

/// Refuses for what is in the commits. `all` is what the push changes from `base` to `pushed`.
fn refuse_what_it_brings(
    trial: &Path,
    base: &str,
    pushed: &str,
    all: &[Change],
) -> Result<Option<String>> {
    // Also what a later commit of the push takes back: the history keeps it.
    let commits = git_run(trial, &["rev-list", &format!("{base}..{pushed}")])?;
    let each = changes(trial, &commits)?;
    for change in all.iter().chain(&each) {
        let path = shown(&change.path);
        if matches!(change.mode.as_str(), "120000" | "160000") {
            return Ok(Some(format!(
                "A push cannot bring a link or a submodule, in any of its commits: {path}. To leave it out: git reset --soft origin/main, then commit without it."
            )));
        }
        if only_the_hub_changes(&folded(&change.path)) {
            return Ok(Some(format!(
                "A push cannot change {path}, in any of its commits. Change it on the hub. To leave it out here: git reset --soft origin/main, then commit without it."
            )));
        }
    }

    let (before, after) = (Tree::read(trial, base)?, Tree::read(trial, pushed)?);
    for change in all.iter().filter(|change| change.mode != "000000") {
        if let ["agents", agent, _, ..] = change.path.split('/').collect::<Vec<_>>().as_slice()
            && !before
                .files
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
        .filter_map(|change| after.files.get(&change.path));
    if sizes.fold(0, |sum, size| size.saturating_add(sum)) > MAX_FILES_BYTES {
        let limit = MAX_FILES_BYTES >> 20;
        return Ok(Some(format!(
            "The changed files are larger than {limit} MB together. Push less at once."
        )));
    }
    Ok(None)
}

/// Refuses for what is in the space now and not in its last commit. The caller holds the locks, but
/// a running agent writes without them.
fn refuse_for_the_files(space: &Path, changes: &[Change]) -> Result<Option<String>> {
    if is_git_operation_in_progress(space) {
        return Ok(Some(UNFINISHED.to_string()));
    }
    let status = [
        "status",
        "--porcelain",
        "-z",
        "--no-renames",
        "--untracked-files=all",
        "--ignored",
    ];
    let status = git_run(space, &status)?;
    let mut uncommitted = BTreeSet::new();
    for entry in status.split_terminator('\0') {
        // A nested repository ends with a slash.
        let path = entry.get(3..).unwrap_or_default().trim_end_matches('/');
        if !entry.starts_with("??") && !entry.starts_with("!!") {
            let path = shown(path);
            return Ok(Some(format!(
                "{path} was changed on the hub during your push. Push again."
            )));
        }
        uncommitted.insert(path);
    }
    // Git would write over a file that a .gitignore names.
    for change in changes.iter().filter(|change| change.old_mode == "000000") {
        let inside = format!("{}/", change.path);
        let below = uncommitted.range(inside.as_str()..).next();
        let below = below.filter(|path| path.starts_with(&inside));
        let on_the_way = with_folders(&change.path).find(|path| uncommitted.contains(path));
        if let Some(path) = on_the_way.or(below.copied()) {
            let path = shown(path);
            return Ok(Some(format!(
                "The hub has its own {path}, which is not committed. Push again. If this comes back, a .gitignore names it: give yours another name."
            )));
        }
    }
    Ok(None)
}

/// The files of a commit, with their sizes.
struct Tree {
    files: HashMap<String, u64>,
}

impl Tree {
    fn read(repo: &Path, commit: &str) -> Result<Self> {
        let list = git_run(repo, &["ls-tree", "-r", "-l", "-z", "--full-tree", commit])?;
        // `<mode> <type> <id> <size>\t<path>`; a submodule has no size.
        let files = list.split_terminator('\0').filter_map(|line| {
            let (about, path) = line.split_once('\t')?;
            let size = about.rsplit(' ').next()?.parse().unwrap_or(0);
            Some((path.to_string(), size))
        });
        Ok(Self {
            files: files.collect(),
        })
    }

    fn names_that_differ_only_in_case(&self) -> BTreeSet<&str> {
        let mut spelled: HashMap<String, BTreeSet<&str>> = HashMap::new();
        for path in self.files.keys().flat_map(|path| with_folders(path)) {
            spelled.entry(folded(path)).or_default().insert(path);
        }
        let twins = spelled.into_values().filter(|names| names.len() > 1);
        twins.flatten().collect()
    }
}

/// `a`, `a/b` and `a/b/c` for `a/b/c`.
fn with_folders(path: &str) -> impl Iterator<Item = &str> {
    let folders = path.match_indices('/').map(|(end, _)| &path[..end]);
    folders.chain([path])
}

/// First to capital letters, because some small letters have the same capital one: `ſ` and `s`.
fn folded(path: &str) -> String {
    path.to_uppercase().to_lowercase()
}

/// A path as it can stand in a sentence on a terminal.
fn shown(path: &str) -> String {
    path.chars()
        .take(200)
        .flat_map(char::escape_debug)
        .collect()
}

/// Git's answer to a push that was not taken, with the sentence as `remote: …` on the terminal.
fn refusal(sentence: &str) -> Vec<u8> {
    let line = |text: &str| format!("{:04x}{text}", text.len() + 4);
    let report = [
        &line("unpack ok\n"),
        &line("ng refs/heads/main refused by the hub\n"),
        "0000",
    ];
    let words = line(&format!("\u{2}{sentence}\n"));
    let report = line(&format!("\u{1}{}", report.concat()));
    let head = "Content-Type: application/x-git-receive-pack-result\r\nCache-Control: no-cache\r\n";
    format!("{head}\r\n{words}{report}0000").into_bytes()
}
