use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::Result;

use super::repo::{
    checkout_is_clean, commits_ahead, current_branch, git_ok, head_commit, is_dirty, is_git_repo,
    outstanding_paths, remove_checkout_dir,
};
use crate::storage::Storage;
use crate::storage::git_traits::{GitCheckoutRecord, GitLeaseRecord};

#[derive(Debug, Clone, Default)]
pub struct FinishOutcome {
    pub integrated: bool,
    pub conflict: bool,
    pub result_commits: Vec<String>,
    pub remote_status: String,
    pub published: bool,
    pub verification: Option<String>,
    pub cleaned_checkouts: Vec<PathBuf>,
    pub preserved_checkouts: Vec<PathBuf>,
}

pub fn finish_owner(storage: &Storage, owner_id: &str, succeeded: bool) -> Result<FinishOutcome> {
    let leases = storage.store().list_git_leases_by_owner(owner_id)?;
    finish_leases(storage, leases, succeeded)
}

pub fn finish_run(storage: &Storage, run_id: &str, succeeded: bool) -> Result<FinishOutcome> {
    let leases = storage.store().list_git_leases_by_run(run_id)?;
    finish_leases(storage, leases, succeeded)
}

fn finish_leases(
    storage: &Storage,
    leases: Vec<GitLeaseRecord>,
    succeeded: bool,
) -> Result<FinishOutcome> {
    let mut outcome = FinishOutcome {
        remote_status: "none".to_string(),
        published: false,
        ..FinishOutcome::default()
    };
    let held: Vec<_> = leases.into_iter().filter(|l| l.state == "held").collect();
    for lease in &held {
        if lease.mode == "live" {
            release_live(storage, lease)?;
        }
    }
    for lease in &held {
        if lease.mode == "isolated" {
            merge_isolated(storage, lease, succeeded, &mut outcome)?;
        }
    }
    retry_pending_integrations(storage, &mut outcome)?;
    outcome.integrated = (outcome.conflict == false
        && outcome.preserved_checkouts.is_empty()
        && held.iter().any(|l| l.mode == "isolated"))
        || held.iter().all(|l| l.mode == "live");
    Ok(outcome)
}

pub fn recover_pending_integrations(storage: &Storage) -> Result<()> {
    let mut outcome = FinishOutcome {
        remote_status: "none".to_string(),
        ..FinishOutcome::default()
    };
    retry_pending_integrations(storage, &mut outcome)
}

fn release_live(storage: &Storage, lease: &GitLeaseRecord) -> Result<()> {
    let outstanding = serde_json::to_string(&outstanding_paths(Path::new(&lease.checkout_path)))
        .unwrap_or_else(|_| "[]".to_string());
    storage
        .store()
        .update_git_lease_state(&lease.id, "released", Some(&outstanding))?;
    Ok(())
}

fn merge_isolated(
    storage: &Storage,
    lease: &GitLeaseRecord,
    succeeded: bool,
    outcome: &mut FinishOutcome,
) -> Result<()> {
    let checkout = PathBuf::from(&lease.checkout_path);
    let live = PathBuf::from(&lease.canonical_path);
    let mut record = checkout_for_lease(storage, &lease.id)?;
    record.outstanding_json =
        serde_json::to_string(&outstanding_paths(&checkout)).unwrap_or_else(|_| "[]".into());

    if !succeeded {
        preserve(storage, lease, &mut record, outcome, "failed")?;
        return Ok(());
    }
    if checkout.exists() && is_dirty(&checkout) {
        preserve(storage, lease, &mut record, outcome, "dirty")?;
        return Ok(());
    }
    if live_writer_busy(storage, &lease.canonical_path)? || is_dirty(&live) {
        storage.store().update_git_lease_state(
            &lease.id,
            "integrating",
            Some(&record.outstanding_json),
        )?;
        record.state = "integrating".to_string();
        storage.store().update_git_checkout(&record)?;
        outcome.preserved_checkouts.push(checkout);
        return Ok(());
    }
    integrate_now(storage, lease, &mut record, outcome)
}

fn integrate_now(
    storage: &Storage,
    lease: &GitLeaseRecord,
    record: &mut GitCheckoutRecord,
    outcome: &mut FinishOutcome,
) -> Result<()> {
    let checkout = PathBuf::from(&lease.checkout_path);
    let live = PathBuf::from(&lease.canonical_path);
    refresh_target(&live)?;
    let base = lease.base_commit.clone().unwrap_or_default();
    let ahead = if checkout.exists() {
        commits_ahead(&checkout, &base)
    } else {
        Vec::new()
    };
    if !ahead.is_empty() {
        match merge_branch(&live, &checkout, &record.branch) {
            MergeResult::Conflict => {
                outcome.conflict = true;
                preserve(storage, lease, record, outcome, "conflict")?;
                return Ok(());
            }
            MergeResult::Failed(err) => {
                preserve(storage, lease, record, outcome, &err)?;
                return Ok(());
            }
            MergeResult::Merged => {}
        }
    }
    let result = if is_git_repo(&live) {
        head_commit(&live).ok()
    } else {
        None
    };
    if let Some(sha) = &result {
        outcome.result_commits.push(sha.clone());
        record.result_commit = Some(sha.clone());
    }
    record.verification = run_combined_verification(&live);
    outcome.verification = record.verification.clone();
    let (remote_status, published) = publish_if_remote(&live);
    record.remote_status = Some(remote_status.clone());
    record.published = published;
    outcome.remote_status = remote_status;
    outcome.published = published;
    storage.store().update_git_lease_state(
        &lease.id,
        "released",
        Some(&record.outstanding_json),
    )?;
    cleanup_if_safe(storage, record, &checkout, outcome)?;
    Ok(())
}

enum MergeResult {
    Merged,
    Conflict,
    Failed(String),
}

fn merge_branch(live: &Path, checkout: &Path, branch: &str) -> MergeResult {
    let checkout_s = checkout.to_string_lossy().to_string();
    if git_ok(live, &["fetch", "--", &checkout_s, branch]).is_err() {
        return MergeResult::Failed("fetch isolated branch failed".to_string());
    }
    match git_ok(
        live,
        &[
            "-c",
            "user.name=Polvo",
            "-c",
            "user.email=polvo@local",
            "merge",
            "--no-ff",
            "--no-edit",
            "FETCH_HEAD",
        ],
    ) {
        Ok(_) => MergeResult::Merged,
        Err(err) => {
            let msg = err.to_string();
            let _ = git_ok(live, &["merge", "--abort"]);
            if msg.contains("CONFLICT") || msg.contains("conflict") {
                MergeResult::Conflict
            } else {
                MergeResult::Failed(msg)
            }
        }
    }
}

fn refresh_target(live: &Path) -> Result<()> {
    if !is_git_repo(live) {
        return Ok(());
    }
    let _ = current_branch(live);
    let _ = git_ok(live, &["rev-parse", "HEAD"]);
    if git_ok(live, &["remote"])
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
    {
        let _ = git_ok(live, &["fetch", "--all"]);
    }
    Ok(())
}

fn publish_if_remote(live: &Path) -> (String, bool) {
    let has_remote = git_ok(live, &["remote"])
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    if !has_remote {
        return ("no_remote".to_string(), false);
    }
    match git_ok(live, &["push"]) {
        Ok(_) => ("pushed".to_string(), true),
        Err(_) => ("rejected".to_string(), false),
    }
}

fn run_combined_verification(live: &Path) -> Option<String> {
    let script = live.join("verify.sh");
    if !script.exists() {
        return None;
    }
    let output = Command::new("sh")
        .arg(&script)
        .current_dir(live)
        .output()
        .ok()?;
    if output.status.success() {
        Some("passed".to_string())
    } else {
        Some(format!(
            "failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn cleanup_if_safe(
    storage: &Storage,
    record: &mut GitCheckoutRecord,
    checkout: &Path,
    outcome: &mut FinishOutcome,
) -> Result<()> {
    let verified_ok = record
        .verification
        .as_deref()
        .map(|v| v == "passed")
        .unwrap_or(true);
    if verified_ok && checkout_is_clean(checkout) {
        remove_checkout_dir(checkout)?;
        record.state = "cleaned".to_string();
        record.cleaned_at =
            Some(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true));
        storage.store().update_git_checkout(record)?;
        outcome.cleaned_checkouts.push(checkout.to_path_buf());
        outcome.integrated = true;
    } else {
        record.state = "preserved".to_string();
        storage.store().update_git_checkout(record)?;
        outcome.preserved_checkouts.push(checkout.to_path_buf());
    }
    Ok(())
}

fn preserve(
    storage: &Storage,
    lease: &GitLeaseRecord,
    record: &mut GitCheckoutRecord,
    outcome: &mut FinishOutcome,
    reason: &str,
) -> Result<()> {
    storage.store().update_git_lease_state(
        &lease.id,
        "preserved",
        Some(&record.outstanding_json),
    )?;
    record.state = "preserved".to_string();
    record.verification = Some(reason.to_string());
    storage.store().update_git_checkout(record)?;
    outcome
        .preserved_checkouts
        .push(PathBuf::from(&lease.checkout_path));
    outcome.integrated = false;
    Ok(())
}

fn checkout_for_lease(storage: &Storage, lease_id: &str) -> Result<GitCheckoutRecord> {
    storage
        .store()
        .list_open_git_checkouts()?
        .into_iter()
        .find(|c| c.lease_id == lease_id)
        .ok_or_else(|| anyhow::anyhow!("isolated checkout record missing for lease {lease_id}"))
}

fn live_writer_busy(storage: &Storage, canonical_path: &str) -> Result<bool> {
    Ok(storage
        .store()
        .list_held_git_leases(canonical_path)?
        .iter()
        .any(|l| l.mode == "live"))
}

fn retry_pending_integrations(storage: &Storage, outcome: &mut FinishOutcome) -> Result<()> {
    let pending: Vec<_> = storage
        .store()
        .list_open_git_checkouts()?
        .into_iter()
        .filter(|c| c.state == "integrating")
        .collect();
    for record in pending {
        if live_writer_busy(storage, &record.canonical_path)? {
            continue;
        }
        let live = PathBuf::from(&record.canonical_path);
        if is_dirty(&live) {
            continue;
        }
        let leases = storage.store().list_git_leases_by_owner(&record.owner_id)?;
        if let Some(lease) = leases.into_iter().find(|l| l.id == record.lease_id) {
            let mut rec = record;
            integrate_now(storage, &lease, &mut rec, outcome)?;
        }
    }
    Ok(())
}
