use anyhow::Result;
use serde_json::json;
use tracing::error;

use crate::plans::launch::schedule_ready_work;
use crate::plans::prompt::compact_result_summary;
use crate::plans::resume::drain_parent_resumes;
use crate::storage::Storage;
use crate::turns::{FinishedTurn, Turns};
use crate::types::{AttemptState, NewPlanNotification, RunId, RunOutcome, SpaceId, ThreadId};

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
    if attempt.state.is_finished() {
        return Ok(());
    }
    let state = match turn.outcome {
        RunOutcome::Succeeded => AttemptState::Succeeded,
        RunOutcome::Cancelled => AttemptState::Cancelled,
        _ => AttemptState::Failed,
    };
    let summary = child_summary(&turns.storage, space_id, &turn.thread_id, &turn.run_id);
    let Some(finished) = turns.storage.finish_attempt(&attempt.id, state, &summary)? else {
        return Ok(());
    };
    notify_parent(turns, space_id, &finished, &summary)?;
    schedule_ready_work(turns, space_id)?;
    drain_parent_resumes(turns, space_id, None);
    Ok(())
}

/// What the child said last, after the run's error if it failed: the error says why, and comes
/// first so the summary's length limit cannot cut it.
fn child_summary(
    storage: &Storage,
    space_id: &SpaceId,
    thread_id: &ThreadId,
    run_id: &RunId,
) -> String {
    let Ok(snapshot) = storage.get_thread_snapshot(space_id, thread_id) else {
        return String::new();
    };
    let error = snapshot
        .runs
        .iter()
        .find(|run| run.id == *run_id)
        .and_then(|run| run.error.as_ref())
        .map(|e| format!("Error ({}): {}", e.code, e.message));
    let reply = snapshot
        .messages
        .iter()
        .rev()
        .find(|m| m.role == "assistant" && !m.text.trim().is_empty())
        .map(|m| m.text.clone());
    let text: Vec<String> = error.into_iter().chain(reply).collect();
    compact_result_summary(&text.join("\n"))
}

fn notify_parent(
    turns: &Turns,
    space_id: &SpaceId,
    attempt: &crate::types::PlanAttemptRecord,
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
        "outcome": attempt.state,
        "summary": summary
    });
    turns
        .storage
        .record_parent_notification(&NewPlanNotification {
            space_id: space_id.clone(),
            plan_run_id: run.plan_run_id,
            attempt_id: attempt.id.clone(),
            parent_thread_id: run.parent_thread_id,
            parent_run_id: run.parent_run_id,
            node_id: attempt.node_id.clone(),
            payload,
        })
}
