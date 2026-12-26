//! What the app shows of the runs that belong to a chat.

use anyhow::Result;
use sandcrab_workflow::{RunFilter, RunId, RunRecord, StepState};

use super::action::action_of;
use super::agent_turn::{AgentTurnWith, request_of};
use super::{ACTION, AGENT_TURN, event_of, event_origin, origin_of, skip_reason};
use crate::delegation::title_of;
use crate::storage::{Storage, outside_message_id};
use crate::turns::Turns;
use crate::types::{SpaceId, ThreadId, WorkflowRunView, WorkflowStepView};

/// The runs that a chat started and those of its events, oldest first, as the app draws them.
pub fn runs_of(
    turns: &Turns,
    space_id: &SpaceId,
    origin: &ThreadId,
) -> Result<Vec<WorkflowRunView>> {
    let Some(engine) = turns.workflows() else {
        return Ok(Vec::new());
    };
    let mut runs = Vec::new();
    for origin in [origin.to_string(), event_origin(origin)] {
        let of_chat = RunFilter {
            origin: Some(origin),
            ..RunFilter::default()
        };
        runs.extend(engine.runs(&of_chat)?);
    }
    runs.reverse();
    runs.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    runs.iter()
        .map(|run| view(&turns.storage, space_id, origin, run))
        .collect()
}

/// One run, if it belongs to a chat of this space.
pub fn run_of(turns: &Turns, space_id: &SpaceId, id: &RunId) -> Result<Option<WorkflowRunView>> {
    let engine = turns.workflows();
    let Some(run) = engine.map(|e| e.run(id)).transpose()?.flatten() else {
        return Ok(None);
    };
    let storage = &turns.storage;
    match origin_of(storage, run.origin.as_deref())? {
        Some((space, origin)) if space == *space_id => {
            view(storage, space_id, &origin, &run).map(Some)
        }
        _ => Ok(None),
    }
}

fn view(
    storage: &Storage,
    space_id: &SpaceId,
    origin: &ThreadId,
    run: &RunRecord,
) -> Result<WorkflowRunView> {
    let mut steps = Vec::new();
    let event = event_of(run.origin.as_deref(), &run.input).ok().flatten();
    // The turn that places the card.
    let mut parent_run_id = None;
    for (def, step) in run.workflow.steps.iter().zip(&run.steps) {
        let with = AgentTurnWith::read(def)
            .ok()
            .filter(|_| def.kind == AGENT_TURN);
        // The turn of the step's latest try, under the key that `StepContext::key` makes. A
        // failed step may have ended with tries that started none: then the last turn it had.
        let first = match step.state {
            StepState::Failed => 1,
            _ => step.attempt.max(1),
        };
        let turn_of = |attempt| {
            let key = format!("{}:{}:{attempt}", run.id, step.id);
            storage.teammate_turn_of_request(space_id, &request_of(key))
        };
        let turn = match &with {
            Some(_) => (first..=step.attempt)
                .rev()
                .find_map(|attempt| turn_of(attempt).transpose())
                .transpose()?,
            None => None,
        };
        // A step of `chat: origin` has its turn in this chat. The run came with it, so the card
        // stands there and not at the turn before.
        if let Some(turn) = turn.as_ref().filter(|turn| turn.thread_id == *origin) {
            parent_run_id.get_or_insert_with(|| turn.run_id.clone());
        }
        // A turn is named by its task, or by the message that it answers; an action step by its
        // action. A turn of this chat has no agent to name.
        let (agent, title) = match with {
            Some(AgentTurnWith::Teammate { agent, task, .. }) => (Some(agent), Some(task)),
            Some(AgentTurnWith::Origin { task }) => (
                None,
                task.or(event.as_ref().map(|event| event.text.clone())),
            ),
            None if def.kind == ACTION => {
                (None, action_of(def).ok().map(|(name, _)| name.to_string()))
            }
            None => (None, None),
        };
        steps.push(WorkflowStepView {
            id: step.id.clone(),
            kind: def.kind.clone(),
            depends_on: def.depends_on.clone(),
            state: step.state,
            skip_reason: skip_reason(run, def, step),
            title: title.map(|t| title_of(&t)).filter(|t| !t.is_empty()),
            agent_id: agent.map(|agent| agent.without_space(space_id)),
            thread_id: turn.map(|turn| turn.thread_id),
        });
    }
    // A run that has no turn here, or none yet, stands at the message of its event.
    if let (None, Some(event)) = (&parent_run_id, &event) {
        let id = outside_message_id(origin, &event.event.extension, &event.id);
        parent_run_id = storage.place_of_outside_message(&id)?;
    }
    Ok(WorkflowRunView {
        id: run.id.clone(),
        name: run.workflow.name.clone(),
        state: run.state,
        event: event.map(|event| event.event),
        parent_run_id: match parent_run_id {
            Some(turn) => Some(turn),
            None => storage.turn_at(origin, &run.created_at)?,
        },
        stopping: false,
        created_at: run.created_at.clone(),
        steps,
    })
}
