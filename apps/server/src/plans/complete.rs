use anyhow::Result;
use serde_json::json;
use tracing::error;

use crate::plans::launch::schedule_ready_work;
use crate::plans::prompt::compact_result_summary;
use crate::plans::resume::drain_parent_resumes;
use crate::storage::Storage;
use crate::turns::{FinishedTurn, Turns};
use crate::types::{NewPlanNotification, RunOutcome, SpaceId, ThreadId};

pub async fn after_turn(turns: Turns, turn: FinishedTurn) {
    if let Err(err) = finish_child_attempt(&turns, &turn).await {
        error!(error = %err, run_id = %turn.run_id, "failed to complete plan child attempt");
    }
    drain_parent_resumes(&turns, &turn.space_id, Some(&turn.thread_id));
}

async fn finish_child_attempt(turns: &Turns, turn: &FinishedTurn) -> Result<()> {
    let space_id = &turn.space_id;
    let Some(attempt) = turns
        .storage
        .find_attempt_by_child_run(space_id, &turn.run_id)?
    else {
        return Ok(());
    };
    if matches!(
        attempt.state.as_str(),
        "succeeded" | "failed" | "cancelled" | "interrupted"
    ) {
        return Ok(());
    }
    let state = match turn.outcome {
        RunOutcome::Succeeded => "succeeded",
        RunOutcome::Cancelled => "cancelled",
        _ => "failed",
    };
    let summary = child_summary(&turns.storage, space_id, &turn.thread_id);
    let Some(finished) = turns.storage.finish_attempt(&attempt.id, state, &summary)? else {
        return Ok(());
    };
    notify_parent(turns, space_id, &finished, &finished.state, &summary).await?;
    schedule_ready_work(turns, space_id)?;
    drain_parent_resumes(turns, space_id, None);
    Ok(())
}

fn child_summary(storage: &Storage, space_id: &SpaceId, thread_id: &ThreadId) -> String {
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
    turns: &Turns,
    space_id: &SpaceId,
    attempt: &crate::types::PlanAttemptRecord,
    state: &str,
    summary: &str,
) -> Result<()> {
    let Some(run) = turns.storage.get_plan_run(space_id, &attempt.plan_run_id)? else {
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
    if let Some(event) = turns
        .storage
        .record_parent_notification(&NewPlanNotification {
            space_id: space_id.clone(),
            plan_run_id: run.plan_run_id,
            attempt_id: attempt.id.clone(),
            parent_thread_id: run.parent_thread_id,
            parent_run_id: run.parent_run_id,
            node_id: attempt.node_id.clone(),
            payload,
        })?
    {
        turns.hub.publish(event).await;
    }
    Ok(())
}
