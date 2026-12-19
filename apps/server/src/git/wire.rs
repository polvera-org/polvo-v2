use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use uuid::Uuid;

use super::integrate::finish_run;
use super::lease::{AcquireOutcome, WriterRequest, acquire_writers, primary_checkout};
use crate::events::EventHub;
use crate::runtime::{Runtime, TurnRequest};
use crate::storage::Storage;
use crate::storage::git_traits::GitDeferredRecord;

pub struct PreparedTurn {
    pub project_dir: String,
    pub deferred: bool,
}

pub fn prepare_turn_checkout(
    storage: &Storage,
    space_id: &str,
    owner_kind: &str,
    owner_id: &str,
    run_id: &str,
    live_project_dir: &str,
    thread_id: &str,
    agent_id: &str,
    text: &str,
    native_session_id: Option<&str>,
    readonly_dir: &str,
) -> Result<PreparedTurn> {
    let req = WriterRequest {
        space_id: Some(space_id.to_string()),
        owner_kind: owner_kind.to_string(),
        owner_id: owner_id.to_string(),
        run_id: Some(run_id.to_string()),
        paths: vec![PathBuf::from(live_project_dir)],
    };
    match acquire_writers(storage, &req)? {
        AcquireOutcome::Granted { grants } => Ok(PreparedTurn {
            project_dir: primary_checkout(&grants, PathBuf::from(live_project_dir).as_path())
                .to_string_lossy()
                .to_string(),
            deferred: false,
        }),
        AcquireOutcome::Deferred { reason } => {
            storage.store().insert_git_deferred(&GitDeferredRecord {
                id: format!("gdef_{}", Uuid::new_v4().simple()),
                space_id: space_id.to_string(),
                owner_kind: owner_kind.to_string(),
                owner_id: owner_id.to_string(),
                run_id: Some(run_id.to_string()),
                thread_id: Some(thread_id.to_string()),
                agent_id: Some(agent_id.to_string()),
                text: Some(text.to_string()),
                native_session_id: native_session_id.map(str::to_string),
                readonly_dir: Some(readonly_dir.to_string()),
                paths_json: serde_json::to_string(&req.paths).unwrap_or_else(|_| "[]".into()),
                reason,
                created_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            })?;
            Ok(PreparedTurn {
                project_dir: live_project_dir.to_string(),
                deferred: true,
            })
        }
    }
}

pub fn finish_run_git(storage: &Storage, run_id: &str, succeeded: bool) {
    if let Err(err) = finish_run(storage, run_id, succeeded) {
        tracing::error!(error = %err, run_id, "failed to finish git writer leases");
    }
}

pub fn resume_deferred_turns(
    storage: Storage,
    hub: EventHub,
    runtime: Arc<dyn Runtime>,
    space_id: &str,
) {
    let Ok(pending) = storage.store().list_git_deferred(Some(space_id)) else {
        return;
    };
    for item in pending {
        if !super::recover::deferred_run_still_active(&storage, &item) {
            let _ = storage.store().delete_git_deferred(&item.id);
            continue;
        }
        if try_resume_one(&storage, &hub, runtime.clone(), &item).is_err() {
            continue;
        }
    }
}

fn try_resume_one(
    storage: &Storage,
    hub: &EventHub,
    runtime: Arc<dyn Runtime>,
    item: &GitDeferredRecord,
) -> Result<()> {
    let paths: Vec<PathBuf> = serde_json::from_str(&item.paths_json).unwrap_or_default();
    let live = paths.first().cloned().unwrap_or_else(|| PathBuf::from("."));
    let req = WriterRequest {
        space_id: Some(item.space_id.clone()),
        owner_kind: item.owner_kind.clone(),
        owner_id: item.owner_id.clone(),
        run_id: item.run_id.clone(),
        paths,
    };
    match acquire_writers(storage, &req)? {
        AcquireOutcome::Deferred { .. } => Ok(()),
        AcquireOutcome::Granted { grants } => {
            storage.store().delete_git_deferred(&item.id)?;
            let Some(run_id) = item.run_id.clone() else {
                return Ok(());
            };
            crate::spaces::spawn_runtime_turn(
                storage.clone(),
                hub.clone(),
                runtime,
                TurnRequest {
                    space_id: item.space_id.clone(),
                    agent_id: item.agent_id.clone().unwrap_or_default(),
                    thread_id: item.thread_id.clone().unwrap_or_default(),
                    run_id,
                    text: item.text.clone().unwrap_or_default(),
                    native_session_id: item.native_session_id.clone(),
                    project_dir: primary_checkout(&grants, &live)
                        .to_string_lossy()
                        .to_string(),
                    readonly_dir: item.readonly_dir.clone().unwrap_or_default(),
                    ..Default::default()
                },
            );
            Ok(())
        }
    }
}
