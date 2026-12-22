use anyhow::Result;
use serde_json::json;
use tracing::error;

use crate::plans::prompt::compose_parent_resume_prompt;
use crate::storage::{NewMessage, StorageError, payload_hash};
use crate::turns::Turns;
use crate::types::{AttemptState, MessageRole, PendingPlanResume, PlanState, SpaceId, ThreadId};

pub fn drain_parent_resumes(
    turns: &Turns,
    space_id: &SpaceId,
    parent_thread_id: Option<&ThreadId>,
) {
    if let Err(err) = resume_parents(turns, space_id, parent_thread_id) {
        error!(error = %err, %space_id, "failed to resume Polvo with plan results");
    }
}

pub fn resume_parents_after_restart(turns: &Turns) -> Result<()> {
    turns.storage.mark_parentless_plan_notifications_resumed()?;
    let pending = turns
        .storage
        .list_unresumed_plan_notifications(None, None)?;
    let mut spaces: Vec<SpaceId> = pending.into_iter().map(|n| n.space_id).collect();
    spaces.sort();
    spaces.dedup();
    for space_id in spaces {
        drain_parent_resumes(turns, &space_id, None);
    }
    Ok(())
}

fn resume_parents(
    turns: &Turns,
    space_id: &SpaceId,
    parent_thread_id: Option<&ThreadId>,
) -> Result<()> {
    turns.storage.mark_parentless_plan_notifications_resumed()?;
    let pending = turns
        .storage
        .list_unresumed_plan_notifications(Some(space_id), parent_thread_id)?;
    for note in pending {
        resume_one(turns, &note)?;
    }
    Ok(())
}

/// Leaves the notification for later when the parent thread is busy.
fn resume_one(turns: &Turns, note: &PendingPlanResume) -> Result<()> {
    let Some(thread_id) = note.parent_thread_id.as_ref() else {
        turns.storage.mark_plan_notification_resumed(&note.id)?;
        return Ok(());
    };
    let snapshot = turns
        .storage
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
        .and_then(|text| AttemptState::try_from(text).ok())
        .unwrap_or(AttemptState::Failed);
    let summary = note
        .payload
        .get("summary")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let prompt = compose_parent_resume_prompt(
        snapshot.as_ref().and_then(|run| run.title.as_deref()),
        snapshot
            .as_ref()
            .map(|run| run.status)
            .unwrap_or(PlanState::Running),
        &note.node_id,
        node_title.as_deref(),
        outcome,
        summary,
    );
    let request_id = format!("plan-resume:{}", note.attempt_id).into();
    let hash = payload_hash(&json!({
        "plan_run_id": note.plan_run_id,
        "attempt_id": note.attempt_id,
        "text": prompt
    }));
    // The chat shows the teammate's reply; the agent gets it inside the prompt that says what to do.
    let from_thread_id: Option<ThreadId> = note
        .payload
        .get("child_thread_id")
        .and_then(|v| v.as_str())
        .map(ThreadId::from);
    let shown = if summary.trim().is_empty() {
        "Finished without a reply."
    } else {
        summary
    };
    let message = NewMessage {
        role: MessageRole::Teammate,
        from_thread_id: from_thread_id.as_ref(),
        step_outcome: Some(outcome),
        text: shown,
    };
    match turns.storage.enqueue(
        &note.space_id,
        &format!("plan:{}", note.plan_run_id),
        &request_id,
        thread_id,
        message,
        &hash,
    ) {
        Ok(enqueued) => {
            turns.storage.mark_plan_notification_resumed(&note.id)?;
            turns.start(&note.space_id, thread_id, prompt, enqueued);
            Ok(())
        }
        Err(StorageError::RunActive { .. }) => Ok(()),
        Err(StorageError::ThreadNotFound) => {
            turns.storage.mark_plan_notification_resumed(&note.id)?;
            Ok(())
        }
        Err(err) => Err(anyhow::anyhow!("failed to enqueue parent resume: {err:?}")),
    }
}
