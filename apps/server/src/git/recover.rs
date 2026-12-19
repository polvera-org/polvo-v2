use std::path::PathBuf;

use anyhow::Result;

use super::integrate::recover_pending_integrations;
use crate::storage::Storage;
use crate::storage::git_traits::GitDeferredRecord;

pub fn reconcile_interrupted_git(storage: &Storage) -> Result<usize> {
    let held = storage.store().list_all_held_git_leases()?;
    let count = held.len();
    for lease in held {
        storage
            .store()
            .update_git_lease_state(&lease.id, "interrupted", None)?;
        if lease.mode == "isolated" {
            preserve_interrupted_checkout(storage, &lease.id)?;
        }
    }
    drop_inactive_deferred(storage)?;
    recover_pending_integrations(storage)?;
    Ok(count)
}

pub fn drop_deferred_run(storage: &Storage, run_id: &str) {
    if let Err(err) = storage.store().delete_git_deferred_by_run(run_id) {
        tracing::error!(error = %err, run_id, "failed to drop deferred Git turn");
    }
}

pub fn deferred_run_still_active(storage: &Storage, item: &GitDeferredRecord) -> bool {
    let (Some(run_id), Some(thread_id)) = (item.run_id.as_deref(), item.thread_id.as_deref())
    else {
        return false;
    };
    let Ok(snapshot) = storage.get_thread_snapshot(&item.space_id, thread_id) else {
        return false;
    };
    snapshot
        .runs
        .iter()
        .any(|run| run.id == run_id && matches!(run.status.as_str(), "queued" | "running"))
}

fn preserve_interrupted_checkout(storage: &Storage, lease_id: &str) -> Result<()> {
    let Some(mut record) = storage
        .store()
        .list_open_git_checkouts()?
        .into_iter()
        .find(|c| c.lease_id == lease_id)
    else {
        return Ok(());
    };
    if PathBuf::from(&record.checkout_path).exists() {
        record.state = "preserved".to_string();
        storage.store().update_git_checkout(&record)?;
    }
    Ok(())
}

fn drop_inactive_deferred(storage: &Storage) -> Result<()> {
    for item in storage.store().list_git_deferred(None)? {
        if !deferred_run_still_active(storage, &item) {
            storage.store().delete_git_deferred(&item.id)?;
        }
    }
    Ok(())
}
