use std::path::{Path, PathBuf};

use anyhow::Result;
use uuid::Uuid;

use super::repo::{
    canonical_project_path, create_isolated_clone, current_branch, head_commit, is_dirty,
    is_git_repo, isolated_checkout_root, outstanding_paths,
};
use crate::storage::Storage;
use crate::storage::git_traits::{GitCheckoutRecord, GitLeaseRecord};

#[derive(Debug, Clone)]
pub struct WriterRequest {
    pub space_id: Option<String>,
    pub owner_kind: String,
    pub owner_id: String,
    pub run_id: Option<String>,
    pub paths: Vec<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct PathGrant {
    pub canonical_path: PathBuf,
    pub checkout_path: PathBuf,
    pub mode: String,
    pub lease_id: String,
}

#[derive(Debug, Clone)]
pub enum AcquireOutcome {
    Granted { grants: Vec<PathGrant> },
    Deferred { reason: String },
}

enum PathPlan {
    Live { canonical: PathBuf },
    Isolated { canonical: PathBuf },
    Defer { reason: String },
}

pub fn acquire_writers(storage: &Storage, req: &WriterRequest) -> Result<AcquireOutcome> {
    if let Some(existing) = existing_grants(storage, &req.owner_id)? {
        return Ok(AcquireOutcome::Granted { grants: existing });
    }
    let mut plans = Vec::new();
    for path in &req.paths {
        match plan_one_path(storage, path)? {
            PathPlan::Defer { reason } => return Ok(AcquireOutcome::Deferred { reason }),
            other => plans.push(other),
        }
    }
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let mut leases = Vec::new();
    let mut grants = Vec::new();
    let mut created_dirs = Vec::new();
    for plan in plans {
        match materialize_plan(storage, req, plan, &now, &mut created_dirs)? {
            OkPair { lease, grant } => {
                leases.push(lease);
                grants.push(grant);
            }
        }
    }
    if !storage.store().insert_git_leases(&leases)? {
        cleanup_created(&created_dirs);
        return Ok(AcquireOutcome::Deferred {
            reason: "live writer claimed the same project first".to_string(),
        });
    }
    persist_checkouts(storage, &leases, &now)?;
    Ok(AcquireOutcome::Granted { grants })
}

struct OkPair {
    lease: GitLeaseRecord,
    grant: PathGrant,
}

fn existing_grants(storage: &Storage, owner_id: &str) -> Result<Option<Vec<PathGrant>>> {
    let held: Vec<_> = storage
        .store()
        .list_git_leases_by_owner(owner_id)?
        .into_iter()
        .filter(|l| l.state == "held")
        .collect();
    if held.is_empty() {
        return Ok(None);
    }
    Ok(Some(
        held.into_iter()
            .map(|l| PathGrant {
                canonical_path: PathBuf::from(l.canonical_path),
                checkout_path: PathBuf::from(l.checkout_path),
                mode: l.mode,
                lease_id: l.id,
            })
            .collect(),
    ))
}

fn plan_one_path(storage: &Storage, path: &Path) -> Result<PathPlan> {
    let canonical = canonical_project_path(path)?;
    let held = storage
        .store()
        .list_held_git_leases(&canonical.to_string_lossy())?;
    if held.is_empty() {
        return Ok(PathPlan::Live { canonical });
    }
    if !is_git_repo(&canonical) {
        return Ok(PathPlan::Defer {
            reason: format!(
                "project {} is busy and is not a Git repository",
                canonical.display()
            ),
        });
    }
    if is_dirty(&canonical) {
        return Ok(PathPlan::Defer {
            reason: format!(
                "uncommitted work on {} prevents a reliable isolated baseline",
                canonical.display()
            ),
        });
    }
    Ok(PathPlan::Isolated { canonical })
}

fn materialize_plan(
    storage: &Storage,
    req: &WriterRequest,
    plan: PathPlan,
    now: &str,
    created_dirs: &mut Vec<PathBuf>,
) -> Result<OkPair> {
    let _ = storage;
    match plan {
        PathPlan::Live { canonical } => {
            let lease_id = format!("lease_{}", Uuid::new_v4().simple());
            let base = if is_git_repo(&canonical) {
                head_commit(&canonical).ok()
            } else {
                None
            };
            let branch = if is_git_repo(&canonical) {
                Some(current_branch(&canonical))
            } else {
                None
            };
            let lease = GitLeaseRecord {
                id: lease_id.clone(),
                canonical_path: canonical.to_string_lossy().to_string(),
                owner_kind: req.owner_kind.clone(),
                owner_id: req.owner_id.clone(),
                space_id: req.space_id.clone(),
                run_id: req.run_id.clone(),
                mode: "live".to_string(),
                checkout_path: canonical.to_string_lossy().to_string(),
                base_commit: base,
                target_branch: branch,
                outstanding_json: serde_json::to_string(&outstanding_paths(&canonical))
                    .unwrap_or_else(|_| "[]".to_string()),
                state: "held".to_string(),
                created_at: now.to_string(),
                released_at: None,
            };
            Ok(OkPair {
                grant: PathGrant {
                    canonical_path: canonical.clone(),
                    checkout_path: canonical,
                    mode: "live".to_string(),
                    lease_id,
                },
                lease,
            })
        }
        PathPlan::Isolated { canonical } => isolated_pair(req, canonical, now, created_dirs),
        PathPlan::Defer { reason } => anyhow::bail!(reason),
    }
}

fn isolated_pair(
    req: &WriterRequest,
    canonical: PathBuf,
    now: &str,
    created_dirs: &mut Vec<PathBuf>,
) -> Result<OkPair> {
    let lease_id = format!("lease_{}", Uuid::new_v4().simple());
    let short = &req.owner_id[req.owner_id.len().saturating_sub(12)..];
    let branch = format!("polvo/{short}");
    let dest = isolated_checkout_root(&canonical).join(&lease_id);
    let base = head_commit(&canonical)?;
    let target = current_branch(&canonical);
    create_isolated_clone(&canonical, &dest, &branch)?;
    created_dirs.push(dest.clone());
    let lease = GitLeaseRecord {
        id: lease_id.clone(),
        canonical_path: canonical.to_string_lossy().to_string(),
        owner_kind: req.owner_kind.clone(),
        owner_id: req.owner_id.clone(),
        space_id: req.space_id.clone(),
        run_id: req.run_id.clone(),
        mode: "isolated".to_string(),
        checkout_path: dest.to_string_lossy().to_string(),
        base_commit: Some(base),
        target_branch: Some(target),
        outstanding_json: "[]".to_string(),
        state: "held".to_string(),
        created_at: now.to_string(),
        released_at: None,
    };
    Ok(OkPair {
        grant: PathGrant {
            canonical_path: canonical,
            checkout_path: dest,
            mode: "isolated".to_string(),
            lease_id,
        },
        lease,
    })
}

fn persist_checkouts(storage: &Storage, leases: &[GitLeaseRecord], now: &str) -> Result<()> {
    for lease in leases {
        if lease.mode != "isolated" {
            continue;
        }
        storage.store().insert_git_checkout(&GitCheckoutRecord {
            id: format!("chk_{}", Uuid::new_v4().simple()),
            lease_id: lease.id.clone(),
            canonical_path: lease.canonical_path.clone(),
            checkout_path: lease.checkout_path.clone(),
            branch: format!(
                "polvo/{}",
                &lease.owner_id[lease.owner_id.len().saturating_sub(12)..]
            ),
            base_commit: lease.base_commit.clone().unwrap_or_default(),
            target_branch: lease.target_branch.clone().unwrap_or_else(|| "main".into()),
            owner_id: lease.owner_id.clone(),
            outstanding_json: lease.outstanding_json.clone(),
            state: "active".to_string(),
            result_commit: None,
            remote_status: None,
            verification: None,
            published: false,
            created_at: now.to_string(),
            cleaned_at: None,
        })?;
    }
    Ok(())
}

fn cleanup_created(dirs: &[PathBuf]) {
    for dir in dirs {
        let _ = std::fs::remove_dir_all(dir);
    }
}

pub fn primary_checkout(grants: &[PathGrant], fallback: &Path) -> PathBuf {
    grants
        .first()
        .map(|g| g.checkout_path.clone())
        .unwrap_or_else(|| fallback.to_path_buf())
}
