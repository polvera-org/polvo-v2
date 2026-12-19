use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::spaces::git::git_run;

pub fn canonical_project_path(path: &Path) -> Result<PathBuf> {
    if path.exists() {
        let canon = std::fs::canonicalize(path)
            .with_context(|| format!("canonicalize {}", path.display()))?;
        if is_git_repo(&canon) {
            if let Ok(top) = git_run(&canon, &["rev-parse", "--show-toplevel"]) {
                let top_path = PathBuf::from(top.trim());
                if let Ok(top_canon) = std::fs::canonicalize(&top_path) {
                    return Ok(top_canon);
                }
            }
        }
        return Ok(canon);
    }
    Ok(path.to_path_buf())
}

pub fn is_git_repo(path: &Path) -> bool {
    path.join(".git").exists()
}

pub fn is_dirty(repo: &Path) -> bool {
    git_run(repo, &["status", "--porcelain"])
        .map(|s| s.lines().any(|l| !l.trim().is_empty()))
        .unwrap_or(false)
}

pub fn head_commit(repo: &Path) -> Result<String> {
    Ok(git_run(repo, &["rev-parse", "HEAD"])?.trim().to_string())
}

pub fn current_branch(repo: &Path) -> String {
    git_run(repo, &["rev-parse", "--abbrev-ref", "HEAD"])
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "main".to_string())
}

pub fn outstanding_paths(repo: &Path) -> Vec<String> {
    git_run(repo, &["status", "--porcelain"])
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.get(3..).unwrap_or(l).trim().to_string())
        .collect()
}

pub fn commits_ahead(repo: &Path, base: &str) -> Vec<String> {
    git_run(repo, &["rev-list", &format!("{base}..HEAD")])
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// Create a guest-safe isolated checkout as a local clone.
///
/// Linked worktrees write an absolute host gitdir into `.git`. Guest Git then
/// fails when the tree is mounted at a different path, and repairing that path
/// would expose unrelated host roots. A local clone keeps a real `.git`
/// directory inside the checkout so guest Git works with only that tree mounted.
pub fn create_isolated_clone(live: &Path, dest: &Path, branch: &str) -> Result<()> {
    if dest.exists() {
        bail!("isolated checkout already exists: {}", dest.display());
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let src = live
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("live repo path is not utf-8"))?;
    let dest_s = dest
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("checkout path is not utf-8"))?;
    let output = Command::new("git")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(["clone", "--no-hardlinks", "--", src, dest_s])
        .output()
        .context("failed to spawn git clone for isolated checkout")?;
    if !output.status.success() {
        bail!(
            "git clone isolated checkout failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    git_run(dest, &["checkout", "-b", branch])?;
    if dest.join(".git").is_file() {
        bail!("isolated checkout must be a clone with its own .git directory");
    }
    Ok(())
}

pub fn isolated_checkout_root(live: &Path) -> PathBuf {
    let name = live.file_name().and_then(|n| n.to_str()).unwrap_or("repo");
    live.parent()
        .unwrap_or(live)
        .join(".polvo-git-checkouts")
        .join(name)
}

pub fn remove_checkout_dir(path: &Path) -> Result<()> {
    if path.exists() {
        std::fs::remove_dir_all(path)
            .with_context(|| format!("failed to remove checkout {}", path.display()))?;
    }
    Ok(())
}

pub fn checkout_is_clean(path: &Path) -> bool {
    path.exists() && !is_dirty(path)
}

pub fn git_ok(repo: &Path, args: &[&str]) -> Result<String> {
    git_run(repo, args)
}
