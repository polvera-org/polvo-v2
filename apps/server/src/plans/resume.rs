use std::sync::Arc;

use anyhow::Result;
use serde_json::json;
use tracing::error;

use crate::events::EventHub;
use crate::plans::prompt::compose_parent_resume_prompt;
use crate::runtime::{Runtime, TurnRequest};
use crate::spaces::spawn_runtime_turn;
use crate::storage::{Storage, StorageError, payload_hash};
use crate::types::PendingPlanResume;

pub async fn drain_parent_resumes(
    storage: Storage,
    hub: EventHub,
    runtime: Arc<dyn Runtime>,
    space_id: &str,
    parent_thread_id: Option<&str>,
) {
    if let Err(err) =
        drain_parent_resumes_inner(&storage, &hub, runtime, Some(space_id), parent_thread_id).await
    {
        error!(error = %err, space_id, "failed to resume Polvo with plan results");
    }
}

pub fn resume_parents_after_restart(
    storage: &Storage,
    hub: &EventHub,
    runtime: Arc<dyn Runtime>,
) -> Result<()> {
    storage
        .store()
        .mark_parentless_plan_notifications_resumed()?;
    let pending = storage
        .store()
        .list_unresumed_plan_notifications(None, None)?;
    let mut spaces: Vec<String> = pending.into_iter().map(|n| n.space_id).collect();
    spaces.sort();
    spaces.dedup();
    for space_id in spaces {
        let storage = storage.clone();
        let hub = hub.clone();
        let runtime = runtime.clone();
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                drain_parent_resumes(storage, hub, runtime, &space_id, None).await;
            });
        }
    }
    Ok(())
}

async fn drain_parent_resumes_inner(
    storage: &Storage,
    hub: &EventHub,
    runtime: Arc<dyn Runtime>,
    space_id: Option<&str>,
    parent_thread_id: Option<&str>,
) -> Result<()> {
    storage
        .store()
        .mark_parentless_plan_notifications_resumed()?;
    let pending = storage
        .store()
        .list_unresumed_plan_notifications(space_id, parent_thread_id)?;
    for note in pending {
        match try_resume_one(storage, hub, runtime.clone(), &note)? {
            ResumeAttempt::Busy => continue,
            ResumeAttempt::Done => {}
        }
    }
    Ok(())
}

enum ResumeAttempt {
    Done,
    Busy,
}

fn try_resume_one(
    storage: &Storage,
    hub: &EventHub,
    runtime: Arc<dyn Runtime>,
    note: &PendingPlanResume,
) -> Result<ResumeAttempt> {
    let Some(thread_id) = note.parent_thread_id.as_deref() else {
        storage.store().mark_plan_notification_resumed(&note.id)?;
        return Ok(ResumeAttempt::Done);
    };
    let snapshot = storage
        .store()
        .get_plan_run(&note.space_id, &note.plan_run_id)?;
    let node_title = snapshot.as_ref().and_then(|run| {
        run.nodes
            .iter()
            .find(|n| n.node_id == note.node_id)
            .map(|n| n.title.clone())
    });
    let outcome = note
        .payload
        .get("outcome")
        .and_then(|v| v.as_str())
        .unwrap_or("failed");
    let summary = note
        .payload
        .get("summary")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let prompt = compose_parent_resume_prompt(
        snapshot.as_ref().and_then(|run| run.title.as_deref()),
        snapshot
            .as_ref()
            .map(|run| run.status.as_str())
            .unwrap_or("running"),
        &note.node_id,
        node_title.as_deref(),
        outcome,
        summary,
    );
    let request_id = format!("plan-resume:{}", note.attempt_id);
    let hash = payload_hash(&json!({
        "plan_run_id": note.plan_run_id,
        "attempt_id": note.attempt_id,
        "text": prompt
    }));
    match storage.enqueue_send(
        &note.space_id,
        &format!("plan:{}", note.plan_run_id),
        &request_id,
        thread_id,
        &prompt,
        &hash,
    ) {
        Ok(enqueued) => {
            storage.store().mark_plan_notification_resumed(&note.id)?;
            if !enqueued.replayed {
                spawn_parent_resume(storage, hub, runtime, note, thread_id, prompt, enqueued)?;
            }
            Ok(ResumeAttempt::Done)
        }
        Err(StorageError::RunActive { .. }) => Ok(ResumeAttempt::Busy),
        Err(StorageError::ThreadNotFound) => {
            storage.store().mark_plan_notification_resumed(&note.id)?;
            Ok(ResumeAttempt::Done)
        }
        Err(err) => Err(anyhow::anyhow!("failed to enqueue parent resume: {err:?}")),
    }
}

fn spawn_parent_resume(
    storage: &Storage,
    hub: &EventHub,
    runtime: Arc<dyn Runtime>,
    note: &PendingPlanResume,
    thread_id: &str,
    prompt: String,
    enqueued: crate::storage::EnqueueSendResult,
) -> Result<()> {
    publish_later(hub.clone(), enqueued.events);
    let prepared = crate::git::prepare_turn_checkout(
        storage,
        &note.space_id,
        "plan-resume",
        &enqueued.ack.run_id,
        &enqueued.ack.run_id,
        &enqueued.project_dir,
        thread_id,
        &enqueued.agent_id,
        &prompt,
        enqueued.native_session_id.as_deref(),
        &enqueued.readonly_dir,
    )?;
    if !prepared.deferred {
        spawn_runtime_turn(
            storage.clone(),
            hub.clone(),
            runtime,
            TurnRequest {
                space_id: note.space_id.clone(),
                agent_id: enqueued.agent_id,
                thread_id: thread_id.to_string(),
                run_id: enqueued.ack.run_id,
                text: prompt,
                native_session_id: enqueued.native_session_id,
                project_dir: prepared.project_dir,
                readonly_dir: enqueued.readonly_dir,
                ..Default::default()
            },
        );
    }
    Ok(())
}

fn publish_later(hub: EventHub, events: Vec<crate::types::EventEnvelope>) {
    if events.is_empty() {
        return;
    }
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            hub.publish_many(&events).await;
        });
    }
}
