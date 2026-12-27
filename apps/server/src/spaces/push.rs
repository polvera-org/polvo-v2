//! A push from an arm into a space. The hub never merges: a push continues from the hub's last
//! commit, or it is refused before a file changes.
//!
//! The push is made to a trial, a repository without files that borrows the commits of the space.
//! What it brings is read there. Only then does the space take the commits, and its files, its index
//! and `main` change one after the other, each by a rename. So a stop of Polvo leaves no file half
//! written: what was placed by then is an uncommitted change like any other.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::ops::ControlFlow;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use tempfile::TempDir;
use tracing::{error, info};

use super::git::{
    checkpoint_space, git_each, git_run, is_git_operation_in_progress, is_on_main, lock_for_repo,
    run_git,
};
use super::lock::lock_agent_files;
use super::place_files::{Found, is_as_seen, look, place_files};
use super::pushed_commits::{Change, MAX_ENTRIES, read_push, shown};
use super::serve_git::{GitRequest, serve_git};
use crate::storage::DoneTask;
use crate::types::TaskId;

const PULL_AND_PUSH: &str = "Pull, then push again: git pull --rebase && git push";
/// Lists all that is not as in the last commit: `XY <path>`.
const STATUS: [&str; 6] = [
    "status",
    "--porcelain",
    "-z",
    "--no-renames",
    "--untracked-files=all",
    "--ignored",
];
/// Where Git writes the files of a push, on the disk of the space. No agent and no commit sees it.
const STAGING: &str = ".git/polvo-push";

/// Holds what has arrived of each push. Only a push that a stop of Polvo cut off leaves something.
pub fn pushes_folder(data_dir: &Path) -> PathBuf {
    data_dir.join("pushes")
}

fn unfinished() -> String {
    format!(
        "A merge or a rebase is unfinished in the folder of this space. Finish it on the hub. {PULL_AND_PUSH}"
    )
}

fn newer_commit() -> String {
    format!("The hub has a newer commit. {PULL_AND_PUSH}")
}

/// Commits all that is uncommitted in the space, so that a push finds the last commit and the
/// files the same. `Some` says why no push can be taken now.
pub fn commit_before_push(space: &Path) -> Result<Option<String>> {
    if is_git_operation_in_progress(space) {
        return Ok(Some(unfinished()));
    }
    if git_run(space, &["rev-parse", "--is-shallow-repository"])?.trim() == "true" {
        return Ok(Some(
            "The hub has only a part of the history of this space (a shallow clone), so it takes no push. If its folder on the hub has a remote with the rest, run there: git fetch --unshallow".to_string(),
        ));
    }
    let _files = lock_agent_files(space);
    // Only a push that a stop of Polvo cut off leaves something. Every push starts here, also one
    // that then finds nothing to bring.
    let _ = std::fs::remove_dir_all(space.join(STAGING));
    checkpoint_space(space, "polvo", "Save everything before a push", None)?;
    Ok(None)
}

/// Makes the push whose request is in the file `request`, and returns the answer for `git` as a CGI
/// program writes it. An error comes before a file has changed. `trial` is an empty folder that no
/// agent can reach. `note_tasks` compares the tasks with what was last written down, and is given the
/// ones that the owner has just changed. `raise` gets the tasks it found done; for those of the push
/// no lock is held.
pub fn take_push(
    space: &Path,
    request: &Path,
    trial: &Path,
    note_tasks: impl Fn(&BTreeSet<TaskId>) -> Vec<DoneTask>,
    raise: impl Fn(&[DoneTask]),
) -> Result<Vec<u8>> {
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
    // So that Git keeps the upload as one pack, where `pushed_commits.rs` sees what came.
    git_run(trial, &["config", "receive.unpackLimit", "1"])?;
    let objects = objects_in(request)?;
    if objects > MAX_ENTRIES {
        return Ok(refusal(&format!(
            "The push brings more than {MAX_ENTRIES} files, folders and commits. Push less at once."
        )));
    }
    let base = main_of(space)?;
    git_run(trial, &["update-ref", "refs/heads/main", &base])?;
    let answer = receive(trial, request)?;
    let pushed = main_of(trial)?;
    if pushed == base {
        // Git refused it, or `git` only asked whether it may push.
        return Ok(answer);
    }
    let changes = match read_push(trial, &base, &pushed, objects)? {
        Ok(changes) => changes,
        Err(reason) => return Ok(refusal(&reason)),
    };

    let files = lock_agent_files(space);
    let lock = lock_for_repo(space);
    let commits = lock.lock().expect("git repo lock poisoned");
    let staged = stage(space, trial, &pushed, &changes)?;
    // What an agent moved until now is not the owner's.
    raise(&note_tasks(&BTreeSet::new()));
    // A running agent writes without the locks. What it wrote before this look, the check finds. What
    // it writes later is not as in this look.
    let seen = look(space, &changes)?;
    if let Some(reason) = refuse_for_the_space(space, &staged, &base, &changes, &seen)? {
        return Ok(refusal(&reason));
    }
    let taken = take_staged(space, &staged, &base, &pushed, &changes, &seen);
    let edited = taken.as_ref().ok().copied().flatten();
    let by_owner = changes
        .iter()
        .filter(|change| Some(&*change.path) != edited);
    let done = note_tasks(&by_owner.filter_map(task_of).collect());
    drop(commits);
    drop(files);
    // A push can finish a thousand tasks, and nobody else has to wait for their events.
    raise(&done);
    if let Some(path) = edited {
        let path = shown(path);
        info!(space = %space.display(), from = base, to = pushed, path, "a push was taken only in part, because a file was changed");
        return Ok(refusal(&format!(
            "{path} was changed on the hub during your push. That change stays, and so do the files that the push had placed. {PULL_AND_PUSH}"
        )));
    }
    if let Err(why) = taken {
        let (space, why) = (space.display(), format!("{why:#}"));
        error!(%space, from = base, to = pushed, error = why, "a push was taken only in part; `git status` in the space shows which files it changed");
        // `git` shows its user no word of an answer with an error status.
        return Ok(refusal(&format!(
            "The hub could not finish your push, and its log says why. The files that it placed are whole and stay there. {PULL_AND_PUSH}"
        )));
    }
    info!(space = %space.display(), from = base, to = pushed, "took a push");
    Ok(answer)
}

/// Brings the commits into the space, and has Git write the files of the push beside its own. No
/// file, index or branch of the space changes. The folder has `files` and the new `index`.
fn stage(space: &Path, trial: &Path, pushed: &str, changes: &[Change]) -> Result<TempDir> {
    // Not by `git fetch`, which a config can lead elsewhere or have start a program.
    for file in std::fs::read_dir(trial.join(".git/objects/pack"))? {
        let file = file?.path();
        if file.extension().is_some_and(|kind| kind == "pack") {
            let mut git = Command::new("git");
            git.stdin(File::open(file)?);
            run_git(&mut git, space, &["index-pack", "--stdin"])?;
        }
    }

    let staging = space.join(STAGING);
    std::fs::create_dir_all(&staging)?;
    let staged = tempfile::tempdir_in(&staging)?;
    // Git makes it only when the push brings a file.
    std::fs::create_dir(staged.path().join("files"))?;
    let index = staged.path().join("index");
    // From the one of the space, so that Git knows the files that stay without reading them.
    std::fs::copy(space.join(".git/index"), &index)?;
    run_on_index(space, &index, &["read-tree", "-m", pushed], Stdio::null())?;
    let brought = changes.iter().filter(|change| !change.is_gone());
    let brought: String = brought.map(|change| format!("{}\0", change.path)).collect();
    let paths = staged.path().join("paths");
    std::fs::write(&paths, brought)?;
    let name = staged.path().file_name().unwrap_or_default();
    let prefix = format!("--prefix={STAGING}/{}/files/", name.display());
    let write = ["checkout-index", "-z", "--stdin", &prefix];
    run_on_index(space, &index, &write, File::open(paths)?.into())?;
    Ok(staged)
}

/// Runs Git in the space with the file `index` in place of its index.
fn run_on_index(space: &Path, index: &Path, args: &[&str], input: Stdio) -> Result<()> {
    let mut git = Command::new("git");
    git.env("GIT_INDEX_FILE", std::path::absolute(index)?);
    run_git(git.stdin(input), space, args)?;
    Ok(())
}

/// Each step is one that the next commit of the space goes on from, should the later ones not come.
/// Stops at a file that was changed since it was `seen`, and returns its path.
fn take_staged<'a>(
    space: &Path,
    staged: &TempDir,
    base: &str,
    pushed: &str,
    changes: &'a [Change],
    seen: &[Found],
) -> Result<Option<&'a str>> {
    let edited = place_files(space, &staged.path().join("files"), changes, seen)?;
    if edited.is_some() {
        return Ok(edited);
    }
    let index = staged.path().join("index");
    // It fails when an agent has changed one of the files again, which is then uncommitted.
    let refresh = ["update-index", "-q", "--refresh"];
    let _ = run_on_index(space, &index, &refresh, Stdio::null());
    // Not by Git, which leaves `index.lock` when it is killed. Then the space takes no commit.
    std::fs::rename(index, space.join(".git/index"))?;
    let main = "refs/heads/main";
    git_run(space, &["update-ref", "-m", "push", main, pushed, base])?;
    Ok(None)
}

/// The task whose own file this is. Only that file says where a task stands.
fn task_of(change: &Change) -> Option<TaskId> {
    let (task, file) = change.path.strip_prefix("tasks/")?.split_once('/')?;
    (file.strip_suffix(".md") == Some(task)).then(|| task.into())
}

fn main_of(repo: &Path) -> Result<String> {
    let id = git_run(repo, &["rev-parse", "--verify", "refs/heads/main"])?;
    Ok(id.trim().to_string())
}

/// Lets Git take the push into the trial, under the settings of `serve_git`, and returns its answer
/// as a CGI program writes it.
fn receive(trial: &Path, request: &Path) -> Result<Vec<u8>> {
    if starts_from_another_commit(request, &main_of(trial)?)? {
        return Ok(refusal(&newer_commit()));
    }
    let length = std::fs::metadata(request)?.len();
    let output = serve_git(trial, &GitRequest::Push { length })
        .stdin(File::open(request)?)
        .output()
        .context("failed to start git")?;
    // It refuses a push also without failing, and then the answer says why.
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

/// How many objects a request says it brings. They follow its lines, which end with `0000`, as
/// `PACK`, a version and the count. None is there when `git` only asks whether it may push.
fn objects_in(request: &Path) -> Result<usize> {
    let mut request = BufReader::new(File::open(request)?);
    let mut length = [0; 4];
    while request.read_exact(&mut length).is_ok() {
        let length = std::str::from_utf8(&length).ok();
        match length.and_then(|length| u64::from_str_radix(length, 16).ok()) {
            Some(0) => break,
            Some(length @ 4..) => io::copy(&mut (&mut request).take(length - 4), &mut io::sink())?,
            _ => return Ok(0),
        };
    }
    let mut start = [0; 12];
    if request.read_exact(&mut start).is_err() || !start.starts_with(b"PACK") {
        return Ok(0);
    }
    let count = u32::from_be_bytes([start[8], start[9], start[10], start[11]]);
    Ok(usize::try_from(count)?)
}

/// Refuses for what is in the space now and not in its last commit, or when Git could not end there.
fn refuse_for_the_space(
    space: &Path,
    staged: &TempDir,
    base: &str,
    changes: &[Change],
    seen: &[Found],
) -> Result<Option<String>> {
    if is_git_operation_in_progress(space) {
        return Ok(Some(unfinished()));
    }
    let locks = ["index.lock", "HEAD.lock", "refs/heads/main.lock"];
    let mut locks = locks.map(|lock| format!(".git/{lock}")).into_iter();
    if let Some(lock) = locks.find(|lock| space.join(lock).exists()) {
        return Ok(Some(format!(
            "Git is at work in the folder of this space, or was stopped there: {lock} exists. Push again. If it stays and no Git runs there, delete that file on the hub."
        )));
    }
    if !is_on_main(space) || main_of(space)? != base {
        return Ok(Some(newer_commit()));
    }
    let was_changed = |path: &str| {
        let path = shown(path);
        format!("{path} was changed on the hub during your push. {PULL_AND_PUSH}")
    };
    let mut uncommitted = BTreeSet::new();
    let changed = git_each(space, &STATUS, Stdio::null(), b'\0', |entry| {
        // A nested repository ends with a slash.
        let path = entry.get(3..).unwrap_or_default().trim_end_matches('/');
        if !entry.starts_with("??") && !entry.starts_with("!!") {
            return ControlFlow::Break(was_changed(path));
        }
        uncommitted.insert(path.to_string());
        ControlFlow::Continue(())
    })?;
    if changed.is_some() {
        return Ok(changed);
    }
    // `git status` does not count a file that a .gitignore names as changed.
    let brought = look(&staged.path().join("files"), changes)?;
    for ((change, seen), brought) in changes.iter().zip(seen).zip(&brought) {
        // A push that was cut off can have placed this one, and an ignored file gets in no commit.
        if !change.is_new() || seen == brought {
            continue;
        }
        let inside = format!("{}/", change.path);
        let below = uncommitted.range(inside.clone()..).next();
        let below = below.filter(|path| path.starts_with(&inside));
        let on_the_way = with_folders(&change.path).find(|path| uncommitted.contains(*path));
        if let Some(path) = on_the_way.or(below.map(String::as_str)) {
            let path = shown(path);
            return Ok(Some(format!(
                "The hub has its own {path}, which is not committed. {PULL_AND_PUSH}. If this comes back, a .gitignore names it: give yours another name."
            )));
        }
    }
    let now = look(space, changes)?;
    let mut all = changes.iter().zip(&now).zip(seen);
    let changed = all.find(|((change, now), seen)| !is_as_seen(change, now, seen));
    Ok(changed.map(|((change, _), _)| was_changed(&change.path)))
}

/// `a`, `a/b` and `a/b/c` for `a/b/c`.
fn with_folders(path: &str) -> impl Iterator<Item = &str> {
    let folders = path.match_indices('/').map(|(end, _)| &path[..end]);
    folders.chain([path])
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
