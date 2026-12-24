//! What the app shows of the runs that a chat started.

use anyhow::Result;
use sandcrab_workflow::{RunFilter, RunId, RunRecord};

use super::action::action_of;
use super::agent_turn::{AgentTurnWith, request_of};
use super::{ACTION, AGENT_TURN, origin_of, skip_reason};
use crate::delegation::title_of;
use crate::storage::Storage;
use crate::turns::Turns;
use crate::types::{SpaceId, ThreadId, WorkflowRunView, WorkflowStepView};

/// The runs that a chat started, oldest first, as the app draws them.
pub fn runs_of(
    turns: &Turns,
    space_id: &SpaceId,
    origin: &ThreadId,
) -> Result<Vec<WorkflowRunView>> {
    let Some(engine) = turns.workflows() else {
        return Ok(Vec::new());
    };
    let of_chat = RunFilter {
        origin: Some(origin.to_string()),
        ..RunFilter::default()
    };
    let mut runs = engine.runs(&of_chat)?;
    runs.reverse();
    runs.iter()
        .map(|run| view(&turns.storage, space_id, origin, run))
        .collect()
}

/// One run, if a chat of this space started it.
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
    for (def, step) in run.workflow.steps.iter().zip(&run.steps) {
        let with = AgentTurnWith::read(def)
            .ok()
            .filter(|_| def.kind == AGENT_TURN);
        // The key of the step's latest try, as `StepContext::key` makes it.
        let key = format!("{}:{}:{}", run.id, step.id, step.attempt);
        let turn = match &with {
            Some(_) if step.attempt > 0 => {
                storage.teammate_turn_of_request(space_id, &request_of(key))?
            }
            _ => None,
        };
        // A teammate's step is named by its task, an action step by its action.
        let title = match &with {
            Some(with) => Some(title_of(&with.task)),
            None if def.kind == ACTION => action_of(def).ok().map(|(name, _)| name.to_string()),
            None => None,
        };
        steps.push(WorkflowStepView {
            id: step.id.clone(),
            kind: def.kind.clone(),
            depends_on: def.depends_on.clone(),
            state: step.state,
            skip_reason: skip_reason(run, def, step),
            title,
            agent_id: with.map(|with| with.agent.without_space(space_id)),
            thread_id: turn.map(|turn| turn.thread_id),
        });
    }
    Ok(WorkflowRunView {
        id: run.id.clone(),
        name: run.workflow.name.clone(),
        state: run.state,
        parent_run_id: storage.turn_at(origin, &run.created_at)?,
        stopping: false,
        created_at: run.created_at.clone(),
        steps,
    })
}
