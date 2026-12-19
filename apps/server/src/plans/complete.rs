use std::sync::Arc;

use anyhow::Result;
use serde_json::json;
use tracing::error;

use crate::events::EventHub;
use crate::plans::launch::launch_ready_nodes;
use crate::plans::prompt::compact_result_summary;
use crate::runtime::Runtime;
use crate::storage::Storage;
use crate::types::{NewPlanNotification, RunOutcome};

pub async fn on_child_run_finished(
    storage: Storage,
    hub: EventHub,
    runtime: Arc<dyn Runtime>,
    space_id: String,
    thread_id: String,
    run_id: String,
    outcome: RunOutcome,
) {
    if let Err(err) = finish_child_attempt(
        &storage, &hub, runtime, &space_id, &thread_id, &run_id, outcome,
    )
    .await
    {
        error!(error = %err, run_id = %run_id, "failed to complete plan child attempt");
    }
}

async fn finish_child_attempt(
    storage: &Storage,
    hub: &EventHub,
    runtime: Arc<dyn Runtime>,
    space_id: &str,
    thread_id: &str,
    run_id: &str,
    outcome: RunOutcome,
) -> Result<()> {
    let Some(attempt) = storage
        .store()
        .find_attempt_by_child_run(space_id, run_id)?
    else {
        return Ok(());
    };
    if matches!(
        attempt.state.as_str(),
        "succeeded" | "failed" | "cancelled" | "interrupted"
    ) {
        return Ok(());
    }
    let state = match outcome {
        RunOutcome::Succeeded => "succeeded",
        RunOutcome::Cancelled => "cancelled",
        _ => "failed",
    };
    let summary = child_summary(storage, space_id, thread_id);
    let Some(finished) = storage
        .store()
        .finish_attempt(&attempt.id, state, &summary)?
    else {
        return Ok(());
    };
    notify_parent(storage, hub, space_id, &finished, &finished.state, &summary).await?;
    launch_ready_nodes(
        storage,
        hub,
        runtime.clone(),
        space_id,
        &finished.plan_run_id,
    )?;
    crate::plans::drain_parent_resumes(storage.clone(), hub.clone(), runtime, space_id, None).await;
    Ok(())
}

fn child_summary(storage: &Storage, space_id: &str, thread_id: &str) -> String {
    let Ok(snapshot) = storage.get_thread_snapshot(space_id, thread_id) else {
        return String::new();
    };
    snapshot
        .messages
        .iter()
        .rev()
        .find(|m| m.role == "assistant" && !m.text.trim().is_empty())
        .map(|m| compact_result_summary(&m.text))
        .unwrap_or_default()
}

async fn notify_parent(
    storage: &Storage,
    hub: &EventHub,
    space_id: &str,
    attempt: &crate::types::PlanAttemptRecord,
    state: &str,
    summary: &str,
) -> Result<()> {
    let Some(run) = storage
        .store()
        .get_plan_run(space_id, &attempt.plan_run_id)?
    else {
        return Ok(());
    };
    let payload = json!({
        "plan_run_id": run.plan_run_id,
        "graph_revision": run.graph_revision,
        "source_revision": run.source_revision,
        "node_id": attempt.node_id,
        "attempt_id": attempt.id,
        "child_thread_id": attempt.child_thread_id,
        "child_run_id": attempt.child_run_id,
        "outcome": state,
        "summary": summary
    });
    if let Some(event) = storage
        .store()
        .record_parent_notification(&NewPlanNotification {
            space_id: space_id.to_string(),
            plan_run_id: run.plan_run_id,
            attempt_id: attempt.id.clone(),
            parent_thread_id: run.parent_thread_id,
            parent_run_id: run.parent_run_id,
            node_id: attempt.node_id.clone(),
            payload,
        })?
    {
        hub.publish(event).await;
    }
    Ok(())
}
