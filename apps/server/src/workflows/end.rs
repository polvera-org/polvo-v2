//! The end of a run: one message, and one turn, for the chat that started it.

use std::collections::HashSet;

use anyhow::{Result, bail};
use sandcrab_workflow::{RunFilter, RunRecord, RunState, StepState};
use tracing::error;

use super::{AGENT_TURN, START_OMITTED, event_of, is_event_run, origin_of, skip_reason};
use crate::delegation::{self, MAX_RESULT_CHARS, result_text};
use crate::storage::{NewMessage, StorageError, TEAMMATE_CALLER, payload_hash};
use crate::turns::Turns;
use crate::types::{MessageRole, RunOutcome};

/// Tells each chat about the runs it started that have ended, one message and one turn for
/// each. A run for a busy chat stays unacknowledged: the end of that chat's turn calls this
/// again, and so does a start of the server. `origin` limits it to the runs with that origin.
pub fn deliver_ends(turns: &Turns, origin: Option<&str>) {
    let Some(engine) = turns.workflows() else {
        return;
    };
    let unheard = RunFilter {
        origin: origin.map(str::to_string),
        unacknowledged: true,
        ..RunFilter::default()
    };
    let mut runs = engine.runs(&unheard).unwrap_or_else(|err| {
        error!(error = %err, "failed to list the workflow runs that ended");
        Vec::new()
    });
    runs.sort_by(|a, b| a.finished_at.cmp(&b.finished_at));
    for run in &runs {
        match deliver_end(turns, run) {
            // A retry by hand has taken the run up again: its next end is told.
            Ok(true) => _ = engine.acknowledge(&run.id),
            Ok(false) => {}
            Err(err) => {
                error!(error = %err, run_id = %run.id, "failed to tell a chat the end of its workflow run")
            }
        }
    }
}

/// Returns whether the chat has the message now, or will never get it.
fn deliver_end(turns: &Turns, run: &RunRecord) -> Result<bool> {
    let storage = &turns.storage;
    // The chat asked for nothing: its card shows how the run ended. So do the settings, when it
    // failed: nobody may be looking at that chat.
    if is_event_run(run.origin.as_deref()) {
        let event = event_of(run.origin.as_deref(), &run.input).ok().flatten();
        let chat = origin_of(storage, run.origin.as_deref())?;
        if let (RunState::Failed, Some(event), Some((space_id, _))) = (run.state, event, chat) {
            storage.note_event_error(&space_id, &event.event.extension, &failure_of(run))?;
        }
        return Ok(true);
    }
    let Some((space_id, thread_id)) = origin_of(storage, run.origin.as_deref())? else {
        // The chat that started the run was deleted.
        return Ok(true);
    };
    let outcome = match run.state {
        RunState::Done => RunOutcome::Succeeded,
        RunState::Cancelled => RunOutcome::Cancelled,
        _ => RunOutcome::Failed,
    };
    let text = end_text(run);
    let message = NewMessage {
        role: MessageRole::Teammate,
        from_thread_id: None,
        step_outcome: Some(outcome),
        delegated_by: None,
        source: None,
        posted_as: None,
        text: &text,
    };
    // One request per end: after a crash between the message and the mark, this sends no second
    // one. A run that a retry reopened ends again at another time, and is told again.
    let ended = run.finished_at.as_deref().unwrap_or_default();
    let request_id = format!("workflow-result:{}:{ended}", run.id).into();
    let hash = payload_hash(&run.id);
    match storage.enqueue(
        &space_id,
        TEAMMATE_CALLER,
        &request_id,
        &thread_id,
        message,
        &hash,
    ) {
        Ok(queued) => {
            let prompt = format!(
                "{END_PROMPT}\n\n{text}\n\n\
                 Verify the outcome against the owner's request. \
                 Do not present a failure as success."
            );
            turns.start(&space_id, &thread_id, prompt, queued);
            Ok(true)
        }
        Err(StorageError::RunActive { .. }) => Ok(false),
        Err(StorageError::ThreadNotFound) => Ok(true),
        Err(err) => bail!("failed to queue the turn: {err:?}"),
    }
}

/// Why a run failed, in one sentence for the owner.
fn failure_of(run: &RunRecord) -> String {
    let failed = run.steps.iter().find(|s| s.state == StepState::Failed);
    let (step, error) = failed.map_or(("?", None), |s| (s.id.as_str(), said(&s.error)));
    let name = &run.workflow.name;
    format!(
        "{name} failed at the step {step}: {}",
        error.unwrap_or("it gave no reason")
    )
}

/// What a step said, if anything.
fn said(text: &Option<String>) -> Option<&str> {
    text.as_deref().map(str::trim).filter(|t| !t.is_empty())
}

/// The first line of what the agent reads when a run it started has ended.
pub const END_PROMPT: &str = "A workflow you started has ended.";

/// What the chat reads: how the run and each step ended, why a step skipped itself, why a step
/// failed, and what the last steps said. A last step is a done step that no done step depends on.
pub(super) fn end_text(run: &RunRecord) -> String {
    // As the card says it: a cancelled run or step was stopped.
    let word = |state: &'static str| {
        if state == "cancelled" {
            "stopped"
        } else {
            state
        }
    };
    let name = &run.workflow.name;
    let mut text = format!("Workflow {name}: {}\n", word(run.state.as_str()));
    for (def, step) in run.workflow.steps.iter().zip(&run.steps) {
        let state = word(step.state.as_str());
        text.push_str(&format!("\n- {}: {state}", step.id));
        if let Some(reason) = skip_reason(run, def, step) {
            text.push_str(&format!(": {reason}"));
        }
    }
    let done: HashSet<_> = run
        .steps
        .iter()
        .filter(|step| step.state == StepState::Done)
        .map(|step| &step.id)
        .collect();
    let mut parts = Vec::new();
    for (def, step) in run.workflow.steps.iter().zip(&run.steps) {
        let is_last = !run
            .workflow
            .steps
            .iter()
            .any(|later| done.contains(&later.id) && later.depends_on.contains(&def.id));
        match step.state {
            StepState::Failed => parts.extend(
                said(&step.error).map(|e| (format!("{} failed", step.id), e, START_OMITTED)),
            ),
            StepState::Done if is_last => {
                // A teammate's whole reply is in its chat. An action has none.
                let omitted = match def.kind.as_str() {
                    AGENT_TURN => delegation::START_OMITTED,
                    _ => START_OMITTED,
                };
                let title = format!("Result of {}", step.id);
                parts.extend(said(&step.output).map(|o| (title, o, omitted)))
            }
            _ => {}
        }
    }
    let room = MAX_RESULT_CHARS / parts.len().max(1);
    for (title, part, omitted) in parts {
        let part = result_text(None, part, room, omitted);
        text.push_str(&format!("\n\n{title}:\n{part}"));
    }
    text
}
