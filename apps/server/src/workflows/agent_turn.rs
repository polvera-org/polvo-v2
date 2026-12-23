//! A teammate's turn as a step of a workflow.

use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use sandcrab_workflow::{StepContext, StepDef, StepError, StepOutcome, StepType};
use serde::Deserialize;
use serde_json::Value;
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;
use tracing::error;

use super::origin_of;
use crate::delegation::{TeammateTurn, result_of, start_teammate_turn};
use crate::storage::Storage;
use crate::turns::Turns;
use crate::types::{AgentId, EventEnvelope, RequestId, RunId, RunOutcome, SpaceId};

/// A teammate's turn as a step of a workflow. Its output is what the teammate said last.
pub(super) struct AgentTurn {
    turns: Turns,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AgentTurnWith {
    pub agent: AgentId,
    pub task: String,
    pub artifact: Option<String>,
}

impl AgentTurnWith {
    pub fn read(step: &StepDef) -> Result<Self, String> {
        let with: Self = serde_json::from_value(step.with.clone()).map_err(|e| e.to_string())?;
        if with.agent.as_str().trim().is_empty() || with.task.trim().is_empty() {
            return Err("`agent` and `task` must not be empty".into());
        }
        Ok(with)
    }
}

/// The id of the request that starts a step's turn: the step's key, so that the same try of the
/// same step finds its turn again.
pub(super) fn request_of(key: String) -> RequestId {
    key.into()
}

impl AgentTurn {
    pub fn new(turns: Turns) -> Self {
        Self { turns }
    }

    async fn turn(&self, ctx: &StepContext) -> Result<StepOutcome> {
        let with = AgentTurnWith::read(&ctx.step).map_err(anyhow::Error::msg)?;
        let storage = &self.turns.storage;
        let (space_id, origin) = origin_of(storage, ctx.origin.as_deref())?
            .context("the chat that started this run was deleted")?;
        let task = task_of(&with.task, ctx);
        let request_id = request_of(ctx.key());
        // Opened before the first look at the database, so that no end is missed.
        let mut events = storage.hub.subscribe(&space_id);
        let started = loop {
            let turn = TeammateTurn {
                agent: &with.agent,
                task: &task,
                artifact: with.artifact.as_deref(),
                from_thread_id: &origin,
                parent: None,
                request_id: &request_id,
            };
            // In place, with no await before the turn is queued under the key: once the engine
            // has dropped this future, no turn starts, and `cancel` finds one that did.
            if let Some(started) = start_teammate_turn(&self.turns, &space_id, turn)? {
                break started;
            }
            // The space runs as many teammates as it may. A place is free when a turn ends.
            a_turn_ended(&mut events, storage, &space_id).await;
        };
        while storage.get_run_end(&space_id, &started.run_id)?.is_none() {
            a_turn_ended(&mut events, storage, &space_id).await;
        }
        let (outcome, text) = result_of(storage, &space_id, &started.run_id)?;
        match outcome {
            RunOutcome::Succeeded => Ok(StepOutcome::Done(text)),
            _ => bail!("{}: {text}", outcome.as_str()),
        }
    }

    /// The step's turn if it was started and has not ended.
    fn running_turn(&self, ctx: &StepContext) -> Result<Option<RunId>> {
        let storage = &self.turns.storage;
        let Some((space_id, _)) = origin_of(storage, ctx.origin.as_deref())? else {
            return Ok(None);
        };
        let request_id = request_of(ctx.key());
        let Some(started) = storage.teammate_turn_of_request(&space_id, &request_id)? else {
            return Ok(None);
        };
        let ended = storage.get_run_end(&space_id, &started.run_id)?.is_some();
        Ok((!ended).then_some(started.run_id))
    }
}

#[async_trait]
impl StepType for AgentTurn {
    fn check(&self, step: &StepDef) -> Result<(), String> {
        AgentTurnWith::read(step).map(|_| ())
    }

    /// Starts the teammate's turn, or finds the one that an earlier call with this key started,
    /// and waits for its end. After a restart the turn that is found was cut off: the step
    /// fails, and its `retry` decides.
    async fn run(&self, ctx: StepContext) -> Result<StepOutcome, StepError> {
        let outcome = self.turn(&ctx).await;
        outcome.map_err(|e| StepError::new(format!("{e:#}")))
    }

    /// Stops the step's turn. Nothing to stop is fine: the turn was never started, or has ended.
    async fn cancel(&self, ctx: StepContext) {
        match self.running_turn(&ctx) {
            Ok(Some(run_id)) => self.turns.runtime.cancel(&run_id).await,
            Ok(None) => {}
            Err(err) => {
                error!(error = %err, key = %ctx.key(), "failed to find a step's turn to stop it")
            }
        }
    }
}

/// What the teammate reads: the step's task, what the run is about, and what the steps before
/// it said.
pub(super) fn task_of(task: &str, ctx: &StepContext) -> String {
    let mut text = task.trim().to_string();
    let input = match &ctx.input {
        Value::Null => String::new(),
        Value::String(input) => input.trim().to_string(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    };
    if !input.is_empty() {
        text.push_str(&format!("\n\nInput:\n{input}"));
    }
    for (step, output) in &ctx.outputs {
        if !output.trim().is_empty() {
            text.push_str(&format!("\n\nResult of {step}:\n{}", output.trim()));
        }
    }
    text
}

/// Waits until a turn of the space has ended. Also returns when the stream lost events, so the
/// caller always looks at the database again.
async fn a_turn_ended(events: &mut Receiver<EventEnvelope>, storage: &Storage, space_id: &SpaceId) {
    loop {
        match events.recv().await {
            Ok(event) if event.kind == "run.finished" => return,
            Ok(_) => {}
            Err(RecvError::Lagged(_)) => return,
            // The hub ends its streams when the server stops.
            Err(RecvError::Closed) => {
                *events = storage.hub.subscribe(space_id);
                return;
            }
        }
    }
}
