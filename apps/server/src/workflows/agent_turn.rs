//! A teammate's turn as a step of a workflow.

use anyhow::{Context, Error, Result, anyhow, bail};
use async_trait::async_trait;
use sandcrab_workflow::{StepContext, StepDef, StepError, StepOutcome, StepType};
use serde::Deserialize;
use serde_json::Value;
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;
use tracing::error;

use super::{START_OMITTED, origin_of};
use crate::delegation::{
    MAX_RESULT_CHARS, TURN_GONE, TeammateTurn, result_of, result_text, start_teammate_turn,
};
use crate::storage::Storage;
use crate::turns::Turns;
use crate::types::{
    AgentId, EventEnvelope, NOT_TRIED_AGAIN, RequestId, RunId, RunOutcome, SpaceId,
};

/// A teammate's turn as a step of a workflow. Its output is what the teammate said last, all of
/// it: an action that depends on the step gets the whole reply.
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

    /// The error of the try before this one, if an action ran in its turn, or may have, and
    /// `retry` started this one: an action is never repeated by itself. Each try that `retry` has left ends with
    /// that error, and the step fails. A try after those is the owner's Retry, and runs.
    fn not_tried_again(&self, ctx: &StepContext) -> Result<Option<String>> {
        if ctx.attempt > ctx.step.retry + 1 {
            return Ok(None);
        }
        let engine = self.turns.workflows().context("the server stops")?;
        let run = engine.run(&ctx.run_id)?;
        let error = run.and_then(|run| run.step(&ctx.step.id)?.error.clone());
        Ok(error.filter(|error| error.contains(NOT_TRIED_AGAIN)))
    }

    async fn turn(&self, ctx: &StepContext) -> Result<StepOutcome> {
        if let Some(error) = self.not_tried_again(ctx).map_err(may_have_acted)? {
            bail!(error);
        }
        let with = AgentTurnWith::read(&ctx.step).map_err(Error::msg)?;
        let (outcome, text) = self.end_of_turn(ctx, &with).await.map_err(may_have_acted)?;
        match outcome {
            RunOutcome::Succeeded => Ok(StepOutcome::Done(text)),
            _ => bail!("{}: {text}", outcome.as_str()),
        }
    }

    /// Starts the step's turn, or finds the one that this key started, and waits for its end:
    /// how it ended, and what it said.
    async fn end_of_turn(
        &self,
        ctx: &StepContext,
        with: &AgentTurnWith,
    ) -> Result<(RunOutcome, String)> {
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
        self.ended(&mut events, &space_id, &request_id, &started.run_id)
            .await?;
        result_of(storage, &space_id, &started.run_id, usize::MAX)
    }

    /// Waits until the step's turn has ended. `events` was opened before the turn was looked
    /// up, so no end is missed. A turn that is gone will never end: an error.
    async fn ended(
        &self,
        events: &mut Receiver<EventEnvelope>,
        space_id: &SpaceId,
        request_id: &RequestId,
        run_id: &RunId,
    ) -> Result<()> {
        let storage = &self.turns.storage;
        while storage.get_run_end(space_id, run_id)?.is_none() {
            if storage
                .teammate_turn_of_request(space_id, request_id)?
                .is_none()
            {
                bail!("{TURN_GONE}");
            }
            a_turn_ended(events, storage, space_id).await;
        }
        Ok(())
    }

    /// Tells the step's turn to stop and waits until it has ended: a retry of the step must not
    /// start a second turn beside it. Nothing to stop is fine: the turn was never started, or
    /// has ended.
    async fn stop(&self, ctx: &StepContext) -> Result<()> {
        let storage = &self.turns.storage;
        let Some((space_id, _)) = origin_of(storage, ctx.origin.as_deref())? else {
            return Ok(());
        };
        let request_id = request_of(ctx.key());
        let mut events = storage.hub.subscribe(&space_id);
        let Some(started) = storage.teammate_turn_of_request(&space_id, &request_id)? else {
            return Ok(());
        };
        if storage.get_run_end(&space_id, &started.run_id)?.is_none() {
            self.turns.runtime.cancel(&started.run_id).await;
        }
        self.ended(&mut events, &space_id, &request_id, &started.run_id)
            .await
    }
}

/// The error of a step that does not know how its turn ended: the database could not be read, or
/// the chat is gone. An action may have run in that turn, so `retry` does not start another.
fn may_have_acted(error: Error) -> Error {
    anyhow!("{error:#}\n\nPolvo cannot tell whether an action ran in this turn, {NOT_TRIED_AGAIN}")
}

#[async_trait]
impl StepType for AgentTurn {
    fn check(&self, step: &StepDef) -> Result<(), String> {
        AgentTurnWith::read(step).map(|_| ())
    }

    /// Starts the teammate's turn, or finds the one that an earlier call with this key started,
    /// and waits for its end. After a restart the turn that is found was cut off: the step
    /// fails, and its `retry` decides, unless an action ran in the turn or may have.
    async fn run(&self, ctx: StepContext) -> Result<StepOutcome, StepError> {
        let outcome = self.turn(&ctx).await;
        outcome.map_err(|e| StepError::new(format!("{e:#}")))
    }

    /// Returns when the step's turn has ended, so the engine's `cancel` does too.
    async fn cancel(&self, ctx: StepContext) {
        if let Err(err) = self.stop(&ctx).await {
            error!(error = %err, key = %ctx.key(), "failed to stop a step's turn")
        }
    }
}

/// What the teammate reads: the step's task, what the run is about, and what the steps before
/// it said. Of a long result it reads the end, as a chat that delegated does.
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
            let output = result_text(None, output.trim(), MAX_RESULT_CHARS, START_OMITTED);
            text.push_str(&format!("\n\nResult of {step}:\n{output}"));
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
