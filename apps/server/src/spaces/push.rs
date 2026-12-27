//! A push from an arm into a space. The hub never merges: a push continues from the hub's last
//! commit, or it is refused before a file changes.
//!
//! The push is first made to a trial, a repository without files that borrows the commits of the
//! space. What it brings is read there. Only then is the same request made to the space.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::ops::ControlFlow;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use tracing::info;

use super::git::{
    add_safe_settings, checkpoint_space, git_each, git_run, is_git_operation_in_progress,
    lock_for_repo,
};
use super::lock::lock_agent_files;
use super::pushed_commits::{Change, MAX_ENTRIES, read_push, shown};
use super::serve_git::{GitRequest, serve_git};
use crate::storage::DoneTask;
use crate::types::TaskId;

/// A sandbox holds these folders open, so they stay when their last file goes.
const SHARED_FOLDERS: [&str; 3] = ["wiki", "tasks", "workflows"];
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
/// How many files one line of the log names.
const MAX_NAMED: usize = 20;

/// Holds what has arrived of each push. Only a push that a stop of Polvo cut off leaves something.
pub fn pushes_folder(data_dir: &Path) -> PathBuf {
    data_dir.join("pushes")
}

fn unfinished() -> String {
    format!(
        "A merge or a rebase is unfinished in the folder of this space. Finish it on the hub. {PULL_AND_PUSH}"
    )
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
    checkpoint_space(space, "polvo", "Save everything before a push", None)?;
    Ok(None)
}

/// Makes the push whose request is in the file `request`, and returns the answer for `git` as a CGI
/// program writes it. `trial` is an empty folder that no agent can reach. `note_tasks` compares the
/// tasks with what was last written down, and is given the ones that the owner has just changed.
/// `raise` gets the tasks it found done; for those of the push no lock is held.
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
    let answer = receive(trial, request)?.answer;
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
    if let Some(reason) = refuse_for_the_files(space, &changes)? {
        return Ok(refusal(&reason));
    }
    // What an agent moved until now is not the owner's.
    raise(&note_tasks(&BTreeSet::new()));
    // Git removes a folder with its last file, but not a folder with another one in it.
    let kept = SHARED_FOLDERS.map(|folder| space.join(folder).join(".polvo-tmp"));
    for folder in &kept {
        let _ = std::fs::create_dir_all(folder);
    }
    let received = receive(space, request);
    let (errors, stopped) = received
        .as_ref()
        .map_or(("", false), |received| (&received.errors, received.stopped));
    let main = main_of(space)?;
    // Git writes the files before it moves `main`, and leaves them when that fails.
    let left = match main == base {
        true => put_files_back(space, trial, &base, &pushed, &changes, errors, stopped)?,
        false => Vec::new(),
    };
    for folder in &kept {
        let _ = std::fs::remove_dir(folder);
    }
    let mut done = Vec::new();
    if main == pushed {
        info!(space = %space.display(), from = base, to = pushed, "took a push");
        done = note_tasks(&changes.iter().filter_map(task_of).collect());
    } else if !left.is_empty() {
        done = note_tasks(&left.iter().filter_map(|(c, _)| task_of(c)).collect());
    }
    drop(commits);
    drop(files);
    // A push can finish a thousand tasks, and nobody else has to wait for their events.
    raise(&done);
    if left.is_empty() {
        return Ok(received?.answer);
    }
    let answer = received?.answer;
    let said = String::from_utf8_lossy(&answer);
    let said = said.split_once("\r\n\r\n").map_or(&*said, |(_, body)| body);
    bail!(
        "{} Git said: {said:?}",
        how_to_take_out(space, &base, &left)
    )
}

/// Takes the files of a push that Git did not finish out of the space again, and returns those that
/// stay. Git takes out all or none: none when it had stopped halfway, or when an agent has changed
/// one of them since.
fn put_files_back<'a>(
    space: &Path,
    trial: &Path,
    base: &str,
    pushed: &str,
    changes: &'a [Change],
    errors: &str,
    stopped: bool,
) -> Result<Vec<Left<'a>>> {
    let files = || files_of_push(space, trial, pushed, changes, errors, stopped);
    let left = files()?;
    if left.is_empty() {
        // Git refused the push before it wrote anything.
        return Ok(left);
    }
    // What is there afterwards says whether it worked.
    let _ = git_run(space, &["read-tree", "-u", "-m", pushed, base]);
    files()
}

/// A change of a push that is in the space, and what to add to its name: whether its file is not
/// whole.
type Left<'a> = (&'a Change, &'static str);

/// The changes of the push that are in the space and not in its last commit. Anything else that is
/// not as in the last commit is what an agent wrote. `errors` is what Git said when it took the push,
/// and `stopped` whether it did not run to its end.
fn files_of_push<'a>(
    space: &Path,
    trial: &Path,
    pushed: &str,
    changes: &'a [Change],
    errors: &str,
    stopped: bool,
) -> Result<Vec<Left<'a>>> {
    let changes: HashMap<_, _> = changes.iter().map(|c| (c.path.as_str(), c)).collect();
    let mut uncommitted: BTreeMap<_, &Change> = BTreeMap::new();
    git_each::<()>(space, &STATUS, Stdio::null(), b'\0', |entry| {
        let change = entry.get(3..).and_then(|path| changes.get_key_value(path));
        uncommitted.extend(change);
        ControlFlow::Continue(())
    })?;
    // A Git that is killed leaves its lock, one that is ended by another signal takes it away. One
    // that cannot write, as on a full disk, names the file.
    let killed = space.join(".git/index.lock").exists();
    let mut left = Vec::new();
    for change in uncommitted.into_values() {
        let failed = format!("error: unable to write file {}", change.path);
        let cut_off = killed || stopped || errors.lines().any(|line| line == failed);
        if let Some(damage) = left_by_push(space, trial, pushed, change, cut_off)? {
            left.push((change, damage));
        }
    }
    // What is not whole is named first, so that it is never one of the "more".
    left.sort_by_key(|(_, damage)| damage.is_empty());
    Ok(left)
}

/// Whether the space has at this path what the push brings, no file or its file, and then `""`.
/// When Git may have been `cut_off`, the start of its file counts too, and no file where one was:
/// Git removes the old one before it writes.
fn left_by_push(
    space: &Path,
    trial: &Path,
    pushed: &str,
    change: &Change,
    cut_off: bool,
) -> Result<Option<&'static str>> {
    let path = space.join(&change.path);
    let found = path.symlink_metadata().ok().filter(|found| !found.is_dir());
    if change.mode == "000000" {
        return Ok(found.is_none().then_some(""));
    }
    if found.is_none() && change.old_mode != "000000" {
        return Ok(cut_off.then_some(" (missing)"));
    }
    if !found.is_some_and(|found| found.is_file()) {
        return Ok(None);
    }
    let mut git = Command::new("git");
    git.current_dir(trial);
    add_safe_settings(&mut git);
    let file = format!("{pushed}:{}", change.path);
    let file = git.args(["cat-file", "blob", &file]).output()?;
    if !file.status.success() {
        bail!("git cat-file: {}", String::from_utf8_lossy(&file.stderr));
    }
    let found = std::fs::read(path)?;
    if found == file.stdout {
        return Ok(Some(""));
    }
    let half = cut_off && file.stdout.starts_with(&found);
    Ok(half.then_some(" (half written)"))
}

/// For the owner, who reads the log on the hub.
fn how_to_take_out(space: &Path, base: &str, left: &[Left]) -> String {
    let named = |changes: Vec<&Left>| {
        let paths = changes.iter().take(MAX_NAMED);
        let paths = paths.map(|(c, damage)| format!("{}{damage}", shown(&c.path)));
        let paths = paths.collect::<Vec<_>>().join(", ");
        match changes.len().saturating_sub(MAX_NAMED) {
            0 => paths,
            more => format!("{paths} and {more} more"),
        }
    };
    let (new, old): (Vec<_>, Vec<_>) = left.iter().partition(|(c, _)| c.old_mode == "000000");
    let mut steps = format!(
        "Git failed during a push, and files of it are left in {}. The last commit before the push is {base}. Take them out in that folder. `git status` shows them until the next push or the end of an agent's turn commits them; these steps work after that too.",
        space.display()
    );
    if !old.is_empty() {
        let old = named(old);
        steps += &format!(
            " Bring back with `git restore --source={base} --staged --worktree <file>`: {old}."
        );
    }
    if !new.is_empty() {
        let new = named(new);
        steps += &format!(" Delete, they are new: {new}.");
    }
    steps + " If Git says that index.lock exists and no Git runs there, delete that file first."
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

struct Received {
    /// As a CGI program writes it.
    answer: Vec<u8>,
    errors: String,
    /// Whether Git, or a part of it, did not run to its end, so that a file can be half written.
    stopped: bool,
}

/// Lets Git take the push into one repository, under the settings of `serve_git`.
fn receive(repo: &Path, request: &Path) -> Result<Received> {
    if starts_from_another_commit(request, &main_of(repo)?)? {
        return Ok(Received {
            answer: refusal(&format!("The hub has a newer commit. {PULL_AND_PUSH}")),
            errors: String::new(),
            stopped: false,
        });
    }
    let length = std::fs::metadata(request)?.len();
    let output = serve_git(repo, &GitRequest::Push { length })
        .stdin(File::open(request)?)
        .output()
        .context("failed to start git")?;
    // It refuses a push also without failing, and then the answer says why.
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    if output.stdout.is_empty() {
        bail!("git http-backend gave no answer: {}", errors.trim());
    }
    // The Git that writes the files can be ended alone, and the one that started it then ends as
    // usual and only says so. It says nothing after SIGINT. `serve_git` keeps Git in English.
    let stopped = !output.status.success()
        || errors
            .lines()
            .any(|line| line.starts_with("error: read-tree died of signal "));
    Ok(Received {
        answer: output.stdout,
        errors,
        stopped,
    })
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

/// Refuses for what is in the space now and not in its last commit. The caller holds the locks, but
/// a running agent writes without them.
fn refuse_for_the_files(space: &Path, changes: &[Change]) -> Result<Option<String>> {
    if is_git_operation_in_progress(space) {
        return Ok(Some(unfinished()));
    }
    let mut uncommitted = BTreeSet::new();
    let changed = git_each(space, &STATUS, Stdio::null(), b'\0', |entry| {
        // A nested repository ends with a slash.
        let path = entry.get(3..).unwrap_or_default().trim_end_matches('/');
        if !entry.starts_with("??") && !entry.starts_with("!!") {
            let path = shown(path);
            return ControlFlow::Break(format!(
                "{path} was changed on the hub during your push. {PULL_AND_PUSH}"
            ));
        }
        uncommitted.insert(path.to_string());
        ControlFlow::Continue(())
    })?;
    if changed.is_some() {
        return Ok(changed);
    }
    // Git would write over a file that a .gitignore names.
    for change in changes.iter().filter(|change| change.old_mode == "000000") {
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
    Ok(None)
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
