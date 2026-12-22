use anyhow::Result;
use serde_json::json;
use tracing::error;

use crate::plans::launch::schedule_ready_work;
use crate::plans::resume::drain_parent_resumes;
use crate::storage::Storage;
use crate::turns::{FinishedTurn, Turns};
use crate::types::{
    AttemptState, MessageRole, NewPlanNotification, RunId, RunOutcome, SpaceId, ThreadId,
};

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

/// What the child said last, after the run's error if it failed: the error says why. The parent
/// gets it whole up to [`MAX_RESULT_CHARS`]; over that the end stays, where a reply concludes.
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
        .find(|m| m.role == MessageRole::Assistant && !m.text.trim().is_empty())
        .map(|m| m.text.trim().to_string())
        .unwrap_or_default();
    result_text(error.as_deref(), &reply, MAX_RESULT_CHARS)
}

/// The error first, then the reply. Over `max` characters the reply loses its start.
fn result_text(error: Option<&str>, reply: &str, max: usize) -> String {
    let error = error.map(|e| format!("{e}\n")).unwrap_or_default();
    let room = max.saturating_sub(error.chars().count());
    let count = reply.chars().count();
    if count <= room {
        return format!("{error}{reply}").trim().to_string();
    }
    let keep = room.saturating_sub(START_OMITTED.chars().count());
    let tail: String = reply.chars().skip(count - keep).collect();
    format!("{error}{START_OMITTED}{tail}")
}

/// The longest result a parent gets, as the handoff of a chat allows.
const MAX_RESULT_CHARS: usize = 12_000;
const START_OMITTED: &str = "[Start omitted. The whole reply is in the teammate's chat.]\n…";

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

#[cfg(test)]
mod tests {
    use super::{START_OMITTED, result_text};

    #[test]
    fn a_result_that_fits_is_whole_with_its_error_first() {
        assert_eq!(result_text(None, "done", 100), "done");
        assert_eq!(result_text(Some("Error (x): y"), "", 100), "Error (x): y");
        assert_eq!(
            result_text(Some("Error (x): y"), "part", 100),
            "Error (x): y\npart"
        );
    }

    #[test]
    fn a_long_result_keeps_its_error_and_its_end() {
        let reply = format!(
            "{}The conclusion. A question for the owner?",
            "ação ".repeat(100)
        );
        let text = result_text(Some("Error (x): y"), &reply, 120);
        assert!(
            text.starts_with(&format!("Error (x): y\n{START_OMITTED}")),
            "{text}"
        );
        assert!(text.ends_with("The conclusion. A question for the owner?"));
        assert!(text.chars().count() <= 120, "{}", text.chars().count());
    }
}
