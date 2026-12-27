use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Seek};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use tracing::warn;

use crate::types::{API_VERSION, GitCommitSummary, GitHistoryResponse, SpaceId};

const GIT_LOCK_RETRIES: usize = 5;
const GIT_LOCK_RETRY_DELAY: Duration = Duration::from_millis(100);

static REPO_LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();

pub(super) fn lock_for_repo(repo: &Path) -> Arc<Mutex<()>> {
    let canon = std::fs::canonicalize(repo).unwrap_or_else(|_| repo.to_path_buf());
    let map_mutex = REPO_LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = map_mutex.lock().expect("repo lock map poisoned");
    map.entry(canon)
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

/// Keep Git from starting the programs that a config names: hooks, the file system monitor and
/// the signing program.
const SAFE_CONFIG: [&str; 4] = [
    "core.fsmonitor=false",
    "core.hooksPath=/dev/null",
    "commit.gpgSign=false",
    // `git status` otherwise starts Git in each nested repository.
    "diff.ignoreSubmodules=all",
];

/// Agents can write the config of a project and put repositories in the wiki. So every Git command
/// of Polvo on the host runs here, in `git_each` or in `serve_git`, with settings that override what a config
/// names. Filters, such as git-lfs, still run: never run a command that reads the working files,
/// such as `git status`, in a project.
pub fn git_run(repo: &Path, args: &[&str]) -> Result<String> {
    run_git(Command::new("git").stdin(Stdio::null()), repo, args)
}

/// Runs a Git command that has its own input or variables as `git_run` does.
pub(super) fn run_git(command: &mut Command, repo: &Path, args: &[&str]) -> Result<String> {
    command.current_dir(repo);
    add_safe_settings(command);
    let output = command
        .args(args)
        .output()
        .with_context(|| format!("failed to spawn git {:?} in {}", args, repo.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        bail!(
            "git {:?} failed (exit {:?}): {}{}",
            args,
            output.status.code(),
            stderr,
            if stdout.is_empty() {
                String::new()
            } else {
                format!(" | {stdout}")
            }
        );
    }

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// No path and no line that Polvo reads from Git comes near it.
const LONGEST_PART: u64 = 64 * 1024;

/// Runs Git as `git_run` does, and gives `take` each part of the output as it arrives, up to the
/// byte `end`. So nobody holds an output that has no limit. Git is stopped when `take` breaks. A
/// part that is too long arrives cut, and is an error unless `take` breaks.
pub(super) fn git_each<T>(
    repo: &Path,
    args: &[&str],
    input: impl Into<Stdio>,
    end: u8,
    mut take: impl FnMut(&str) -> ControlFlow<T>,
) -> Result<Option<T>> {
    let mut errors = tempfile::tempfile()?;
    let mut command = Command::new("git");
    command.current_dir(repo).stdin(input);
    add_safe_settings(&mut command);
    let mut git = command
        .args(args)
        .stdout(Stdio::piped())
        .stderr(errors.try_clone()?)
        .spawn()
        .with_context(|| format!("failed to spawn git {args:?}"))?;
    let mut output = BufReader::new(git.stdout.take().context("git has no output")?);
    let mut read = || -> Result<Option<T>> {
        let mut part = Vec::new();
        loop {
            part.clear();
            (&mut output)
                .take(LONGEST_PART)
                .read_until(end, &mut part)?;
            if part.is_empty() {
                return Ok(None);
            }
            let whole = part.pop_if(|last| *last == end).is_some();
            if let ControlFlow::Break(found) = take(&String::from_utf8_lossy(&part)) {
                return Ok(Some(found));
            }
            if !whole {
                bail!("git {args:?} wrote a part that is too long or cut off");
            }
        }
    };
    let found = read();
    if !matches!(found, Ok(None)) {
        // It fails when Git has ended.
        let _ = git.kill();
        git.wait()?;
        return found;
    }
    let status = git.wait()?;
    if !status.success() {
        let mut said = String::new();
        errors.rewind()?;
        errors.take(4096).read_to_string(&mut said)?;
        bail!("git {args:?} failed ({status}): {}", said.trim());
    }
    Ok(None)
}

pub(super) fn add_safe_settings(command: &mut Command) {
    command
        .env("GIT_TERMINAL_PROMPT", "0")
        // Reads such as `git status` must not take the index lock that a commit needs.
        .env("GIT_OPTIONAL_LOCKS", "0")
        // Paths are file names, so `[a].md` must not match `a.md`.
        .env("GIT_LITERAL_PATHSPECS", "1")
        // A partial clone fetches missing objects with a command from its config.
        .env("GIT_NO_LAZY_FETCH", "1");
    for setting in SAFE_CONFIG {
        command.args(["-c", setting]);
    }
}

/// False also when a commit is checked out without a branch.
pub fn is_on_main(repo: &Path) -> bool {
    git_run(repo, &["symbolic-ref", "HEAD"]).is_ok_and(|head| head.trim() == "refs/heads/main")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectRepoKind {
    GitRepo { is_worktree: bool },
    Subfolder { parent_repo: PathBuf },
    OrdinaryFolder,
}

#[derive(Debug, Clone)]
pub struct ProjectRepoProbe {
    pub canonical_path: PathBuf,
    pub kind: ProjectRepoKind,
    pub remote_url: Option<String>,
}

/// Inspect a local directory before attaching it as a project.
/// Never accidentally versions a parent repository or creates a nested `.git` inside a parent repo.
pub fn detect_repo_kind(path: &Path) -> Result<ProjectRepoProbe> {
    if !path.exists() {
        std::fs::create_dir_all(path)
            .with_context(|| format!("failed to create project directory {}", path.display()))?;
    }
    if !path.is_dir() {
        bail!("project path is not a directory: {}", path.display());
    }
    let canonical = std::fs::canonicalize(path)?;

    // Check if `path` itself is a Git root or linked worktree (has `.git` dir or `.git` file)
    let dot_git = canonical.join(".git");
    if dot_git.exists() {
        let is_worktree = dot_git.is_file();
        let remote_url = read_safe_remote_url(&canonical);
        return Ok(ProjectRepoProbe {
            canonical_path: canonical,
            kind: ProjectRepoKind::GitRepo { is_worktree },
            remote_url,
        });
    }

    // Check if an ancestor is a Git repository
    if let Ok(top) = git_run(&canonical, &["rev-parse", "--show-toplevel"]) {
        let top_path = PathBuf::from(top.trim());
        if let Ok(top_canon) = std::fs::canonicalize(&top_path)
            && top_canon != canonical
        {
            let remote_url = read_safe_remote_url(&top_canon);
            return Ok(ProjectRepoProbe {
                canonical_path: canonical,
                kind: ProjectRepoKind::Subfolder {
                    parent_repo: top_canon,
                },
                remote_url,
            });
        }
    }

    // Standalone ordinary folder (or new empty dir)
    Ok(ProjectRepoProbe {
        canonical_path: canonical,
        kind: ProjectRepoKind::OrdinaryFolder,
        remote_url: None,
    })
}

/// Initialize local versioning in place for a standalone ordinary folder (never for existing repos or subfolders).
pub fn initialize_ordinary_folder_history(folder: &Path) -> Result<Option<String>> {
    let probe = detect_repo_kind(folder)?;
    if probe.kind != ProjectRepoKind::OrdinaryFolder {
        return Ok(None);
    }

    let lock = lock_for_repo(folder);
    let _guard = lock.lock().expect("git repo lock poisoned");

    let gitignore = folder.join(".gitignore");
    if !gitignore.exists() {
        std::fs::write(
            &gitignore,
            "node_modules/\ntarget/\ndist/\n.DS_Store\n*.tmp\n.polvo-tmp/\n",
        )?;
    }

    git_run(folder, &["init", "-b", "main"]).or_else(|_| git_run(folder, &["init"]))?;
    commit_changes(folder, "Polvo: initial folder history baseline", None)
}

/// Detect merge, rebase, cherry-pick, or revert in progress so automatic commits pause safely.
pub fn is_git_operation_in_progress(repo: &Path) -> bool {
    let git_dir = match git_run(repo, &["rev-parse", "--git-dir"]) {
        Ok(s) => {
            let p = PathBuf::from(s.trim());
            if p.is_absolute() { p } else { repo.join(p) }
        }
        Err(_) => return false,
    };

    [
        "MERGE_HEAD",
        "REBASE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "rebase-merge",
        "rebase-apply",
    ]
    .iter()
    .any(|marker| git_dir.join(marker).exists())
}

/// Commit changes to a repository, one Polvo checkpoint at a time per repository.
/// - Never creates empty commits (returns `Ok(None)` when clean).
/// - Pauses cleanly if a merge/rebase is in progress.
/// - Leaves nested repositories out.
/// - When `paths` is `Some(...)`, commits only those paths. Other changed or staged files stay as
///   they are, because the owner or another agent may still be working on them.
pub fn checkpoint_space(
    repo: &Path,
    actor: &str,
    purpose: &str,
    paths: Option<&[&str]>,
) -> Result<Option<String>> {
    let lock = lock_for_repo(repo);
    let _guard = lock.lock().expect("git repo lock poisoned");

    let message = format!("[{actor}] {purpose}");
    let result = commit_when_unlocked(repo, &message, paths);
    if let Err(err) = &result {
        warn!(repo = %repo.display(), purpose, error = %err, "checkpoint was not saved");
    }
    result
}

/// Other programs, such as the owner's editor, hold Git's own lock files for short moments.
/// Wait for them, and never delete a lock that Polvo did not create.
fn commit_when_unlocked(
    repo: &Path,
    message: &str,
    paths: Option<&[&str]>,
) -> Result<Option<String>> {
    for _ in 0..GIT_LOCK_RETRIES {
        match commit_changes(repo, message, paths) {
            Err(err) if err.to_string().contains(".lock") => {
                std::thread::sleep(GIT_LOCK_RETRY_DELAY);
            }
            result => return result,
        }
    }
    commit_changes(repo, message, paths)
}

fn commit_changes(repo: &Path, message: &str, paths: Option<&[&str]>) -> Result<Option<String>> {
    if is_git_operation_in_progress(repo) {
        bail!("git merge or rebase in progress; automatic checkpoints are paused");
    }

    // `git commit` rejects the whole list if one path is missing and was never tracked.
    let mut changed = Vec::new();
    let mut untracked = Vec::new();
    for path in paths.unwrap_or(&["."]) {
        let status = git_run(
            repo,
            &[
                "status",
                "--porcelain",
                "-z",
                "--no-renames",
                "--untracked-files=all",
                "--",
                path,
            ],
        )?;
        // Git lists files here, so a folder is a nested repository.
        let entries: Vec<&str> = status
            .split_terminator('\0')
            .filter(|entry| !(entry.starts_with("?? ") && entry.ends_with('/')))
            .collect();
        if !entries.is_empty() {
            changed.push(*path);
        }
        let new_files = entries.iter().filter_map(|entry| entry.strip_prefix("?? "));
        untracked.extend(new_files.map(str::to_string));
    }
    if changed.is_empty() {
        return Ok(None);
    }

    // Name each new file: `git add` of a folder starts Git in the repositories it already tracks.
    // In groups, because the system limits the length of a command.
    for files in untracked.chunks(1000) {
        let files: Vec<&str> = files.iter().map(String::as_str).collect();
        git_run(repo, &[&["add", "--"], files.as_slice()].concat())?;
    }

    let commit = [
        "-c",
        "user.name=Polvo",
        "-c",
        "user.email=polvo@local",
        "commit",
        "--only",
        "-m",
        message,
        "--",
    ];
    if let Err(err) = git_run(repo, &[&commit, changed.as_slice()].concat()) {
        // A staged change that was taken back in the files shows as changed, and Git then finds
        // nothing to commit.
        let same = ["diff", "--quiet", "--no-ext-diff", "HEAD", "--"];
        if git_run(repo, &[&same, changed.as_slice()].concat()).is_err() {
            return Err(err);
        }
        git_run(
            repo,
            &[&["reset", "--quiet", "--"], changed.as_slice()].concat(),
        )?;
        return Ok(None);
    }
    let sha = git_run(repo, &["rev-parse", "HEAD"])?.trim().to_string();
    Ok(Some(sha))
}

/// Strip any embedded credentials from a remote URL before storing in portable `projects/<id>.yaml`.
pub fn read_safe_remote_url(repo: &Path) -> Option<String> {
    let raw = git_run(repo, &["remote", "get-url", "origin"]).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(mut parsed) = url::Url::parse(trimmed) {
        let _ = parsed.set_username("");
        let _ = parsed.set_password(None);
        return Some(parsed.to_string());
    }
    // SSH-style git@host:org/repo.git has no secret password
    Some(trimmed.to_string())
}

pub fn current_branch(repo: &Path) -> String {
    git_run(repo, &["rev-parse", "--abbrev-ref", "HEAD"])
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "main".to_string())
}

/// The count of modified files is only for the space itself, because `git status` in a project can
/// run programs that an agent chose.
pub fn read_git_history(
    repo: &Path,
    space_id: &SpaceId,
    project_id: Option<&str>,
    kind: &str,
    limit: usize,
) -> Result<GitHistoryResponse> {
    let paused = is_git_operation_in_progress(repo);
    let branch = current_branch(repo);

    let dirty_count = project_id.is_none().then(|| {
        git_run(repo, &["status", "--porcelain"])
            .map(|s| s.lines().count())
            .unwrap_or(0)
    });

    let has_remote = git_run(repo, &["remote"])
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);

    let (ahead, behind) = if has_remote {
        git_run(
            repo,
            &["rev-list", "--left-right", "--count", "HEAD...@{u}"],
        )
        .ok()
        .and_then(|s| {
            let mut parts = s.split_whitespace();
            let a = parts.next()?.parse::<usize>().ok()?;
            let b = parts.next()?.parse::<usize>().ok()?;
            Some((a, b))
        })
        .unwrap_or((0, 0))
    } else {
        (0, 0)
    };

    let limit_arg = format!("-n{}", limit.clamp(1, 100));
    // Not `git log`: its settings can run a program to check signatures.
    let log_out = git_run(
        repo,
        &[
            "rev-list",
            &limit_arg,
            "--pretty=format:%H%x1f%h%x1f%s%x1f%an%x1f%aI",
            "HEAD",
        ],
    )
    .unwrap_or_default();

    let mut commits = Vec::new();
    for line in log_out.lines() {
        let parts: Vec<&str> = line.split('\x1f').collect();
        if parts.len() == 5 {
            commits.push(GitCommitSummary {
                sha: parts[0].to_string(),
                short_sha: parts[1].to_string(),
                summary: parts[2].to_string(),
                author: parts[3].to_string(),
                timestamp: parts[4].to_string(),
            });
        }
    }

    let status_hint = if paused {
        Some(
            "Automatic history saves are paused while a Git merge or rebase is in progress."
                .to_string(),
        )
    } else if kind == "ordinary_folder" {
        Some(
            "Local history is tracked automatically in this folder (no remote connected)."
                .to_string(),
        )
    } else if !has_remote {
        Some("Local commits only; connect a remote to sync.".to_string())
    } else if ahead > 0 {
        Some(format!("{ahead} local commit(s) not yet published."))
    } else {
        None
    };

    Ok(GitHistoryResponse {
        v: API_VERSION,
        space_id: space_id.clone(),
        project_id: project_id.map(str::to_string),
        kind: kind.to_string(),
        branch,
        dirty_count,
        ahead,
        behind,
        has_remote,
        paused,
        status_hint,
        commits,
    })
}
