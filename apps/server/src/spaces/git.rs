use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};

use anyhow::{Context, Result, bail};

use crate::types::{API_VERSION, GitCommitSummary, GitHistoryResponse};

static REPO_LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();

fn lock_for_repo(repo: &Path) -> Arc<Mutex<()>> {
    let canon = std::fs::canonicalize(repo).unwrap_or_else(|_| repo.to_path_buf());
    let map_mutex = REPO_LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = map_mutex.lock().expect("repo lock map poisoned");
    map.entry(canon)
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

pub fn git_run(repo: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .current_dir(repo)
        .env("GIT_TERMINAL_PROMPT", "0")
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
        if let Ok(top_canon) = std::fs::canonicalize(&top_path) {
            if top_canon != canonical {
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
    git_run(folder, &["add", "-A"])?;

    let status = git_run(folder, &["status", "--porcelain"])?;
    if status.trim().is_empty() {
        return Ok(None);
    }

    git_run(
        folder,
        &[
            "-c",
            "user.name=Polvo",
            "-c",
            "user.email=polvo@local",
            "commit",
            "-m",
            "Polvo: initial folder history baseline",
        ],
    )?;
    let sha = git_run(folder, &["rev-parse", "HEAD"])?.trim().to_string();
    Ok(Some(sha))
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

/// Serialize a local Git checkpoint.
/// - Never creates empty commits (returns `Ok(None)` when clean).
/// - Pauses cleanly if a merge/rebase is in progress.
/// - When `paths` is `Some(...)`, commits ONLY those paths using `--only` so unrelated user staging
///   in an existing Git repository is preserved untouched!
pub fn checkpoint_space(
    repo: &Path,
    actor: &str,
    purpose: &str,
    paths: Option<&[&str]>,
) -> Result<Option<String>> {
    let lock = lock_for_repo(repo);
    let _guard = lock.lock().expect("git repo lock poisoned");

    if is_git_operation_in_progress(repo) {
        bail!("git merge or rebase in progress; automatic checkpoints are paused");
    }

    let message = format!("[{actor}] {purpose}");

    match paths {
        Some(path_list) if !path_list.is_empty() => {
            // Check whether any of the specified paths have working-tree changes
            let mut status_args = vec!["status", "--porcelain", "--"];
            status_args.extend_from_slice(path_list);
            let status = git_run(repo, &status_args)?;
            if status.trim().is_empty() {
                return Ok(None);
            }

            // Use `git commit --only -- <paths>` if all paths are already tracked, or stage only
            // untracked files from `path_list` via a temporary index? Better: check if there are
            // unrelated staged changes. If not, normal add + commit; if there ARE unrelated staged
            // changes, use GIT_INDEX_FILE copy or `git commit --only` after `git add -N` so the
            // user's existing staging area is NEVER swept into the commit!
            let staged_other = has_unrelated_staged_changes(repo, path_list);
            if staged_other {
                // Use an isolated temporary index seeded from HEAD so unrelated user staging is untouched
                let tmp_index = repo.join(format!(
                    ".git/.polvo-index-{}",
                    uuid::Uuid::new_v4().simple()
                ));
                let commit_res = (|| -> Result<String> {
                    // Seed temp index from HEAD (if HEAD exists)
                    let mut read_tree = Command::new("git");
                    read_tree
                        .current_dir(repo)
                        .env("GIT_TERMINAL_PROMPT", "0")
                        .env("GIT_INDEX_FILE", &tmp_index)
                        .args(["read-tree", "HEAD"]);
                    let _ = read_tree.output();

                    // Add ONLY target paths into temp index
                    let mut add_cmd = Command::new("git");
                    add_cmd
                        .current_dir(repo)
                        .env("GIT_TERMINAL_PROMPT", "0")
                        .env("GIT_INDEX_FILE", &tmp_index)
                        .arg("add")
                        .arg("--");
                    for p in path_list {
                        add_cmd.arg(p);
                    }
                    let add_out = add_cmd.output()?;
                    if !add_out.status.success() {
                        bail!(
                            "git add (isolated index) failed: {}",
                            String::from_utf8_lossy(&add_out.stderr)
                        );
                    }

                    // Write tree and commit-tree
                    let tree_out = Command::new("git")
                        .current_dir(repo)
                        .env("GIT_TERMINAL_PROMPT", "0")
                        .env("GIT_INDEX_FILE", &tmp_index)
                        .args(["write-tree"])
                        .output()?;
                    if !tree_out.status.success() {
                        bail!("git write-tree failed");
                    }
                    let tree_sha = String::from_utf8_lossy(&tree_out.stdout).trim().to_string();

                    let head_sha = git_run(repo, &["rev-parse", "HEAD"])
                        .ok()
                        .map(|s| s.trim().to_string());
                    let mut ct = Command::new("git");
                    ct.current_dir(repo)
                        .env("GIT_TERMINAL_PROMPT", "0")
                        .env("GIT_AUTHOR_NAME", "Polvo")
                        .env("GIT_AUTHOR_EMAIL", "polvo@local")
                        .env("GIT_COMMITTER_NAME", "Polvo")
                        .env("GIT_COMMITTER_EMAIL", "polvo@local")
                        .arg("commit-tree")
                        .arg(&tree_sha);
                    if let Some(parent) = &head_sha {
                        ct.arg("-p").arg(parent);
                    }
                    ct.arg("-m").arg(&message);
                    let ct_out = ct.output()?;
                    if !ct_out.status.success() {
                        bail!("git commit-tree failed");
                    }
                    let new_sha = String::from_utf8_lossy(&ct_out.stdout).trim().to_string();

                    // Advance HEAD ref without touching the user's real index!
                    git_run(repo, &["update-ref", "HEAD", &new_sha])?;
                    Ok(new_sha)
                })();
                let _ = std::fs::remove_file(&tmp_index);
                return Ok(Some(commit_res?));
            }

            let mut add_args = vec!["add", "--"];
            add_args.extend_from_slice(path_list);
            git_run(repo, &add_args)?;

            let diff_cached = git_run(repo, &["diff", "--cached", "--name-only"])?;
            if diff_cached.trim().is_empty() {
                return Ok(None);
            }

            git_run(
                repo,
                &[
                    "-c",
                    "user.name=Polvo",
                    "-c",
                    "user.email=polvo@local",
                    "commit",
                    "-m",
                    &message,
                ],
            )?;
        }
        _ => {
            git_run(repo, &["add", "-A"])?;
            let diff_cached = git_run(repo, &["diff", "--cached", "--name-only"])?;
            if diff_cached.trim().is_empty() {
                return Ok(None);
            }
            git_run(
                repo,
                &[
                    "-c",
                    "user.name=Polvo",
                    "-c",
                    "user.email=polvo@local",
                    "commit",
                    "-m",
                    &message,
                ],
            )?;
        }
    }

    let sha = git_run(repo, &["rev-parse", "HEAD"])?.trim().to_string();
    Ok(Some(sha))
}

fn has_unrelated_staged_changes(repo: &Path, target_paths: &[&str]) -> bool {
    let Ok(staged) = git_run(repo, &["diff", "--cached", "--name-only"]) else {
        return false;
    };
    for line in staged.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let is_target = target_paths
            .iter()
            .any(|tp| line == *tp || line.starts_with(&format!("{tp}/")));
        if !is_target {
            return true;
        }
    }
    false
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

pub fn read_git_history(
    repo: &Path,
    space_id: &str,
    project_id: Option<&str>,
    kind: &str,
    limit: usize,
) -> Result<GitHistoryResponse> {
    let paused = is_git_operation_in_progress(repo);
    let branch = git_run(repo, &["rev-parse", "--abbrev-ref", "HEAD"])
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "main".to_string());

    let dirty_count = git_run(repo, &["status", "--porcelain"])
        .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count())
        .unwrap_or(0);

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
    let log_out = git_run(
        repo,
        &[
            "log",
            &limit_arg,
            "--pretty=format:%H%x1f%h%x1f%s%x1f%an%x1f%aI",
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
        space_id: space_id.to_string(),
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
