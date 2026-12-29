//! A teammate's turn as a step of a workflow.

use anyhow::{Context, Error, Result, anyhow, bail};
use async_trait::async_trait;
use sandcrab_workflow::{StepContext, StepDef, StepError, StepOutcome, StepType};
use serde::Deserialize;
use serde_json::Value;
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;
use tracing::error;

use super::{START_OMITTED, event_of, origin_of};
use crate::delegation::{
    MAX_RESULT_CHARS, OutsideText, OutsideTurn, TURN_GONE, TeammateTurn, result_of, result_text,
    start_outside_turn, start_teammate_turn,
};
use crate::storage::{Storage, outside_message_id};
use crate::turns::Turns;
use crate::types::{
    AgentId, EventEnvelope, NOT_TRIED_AGAIN, OutsideSource, RequestId, RunId, RunOutcome, SpaceId,
};

/// A teammate's turn as a step of a workflow. Its output is what the teammate said last, all of
/// it: an action that depends on the step gets the whole reply.
pub(super) struct AgentTurn {
    turns: Turns,
}

/// Whose turn a step is.
pub(super) enum AgentTurnWith {
    /// A teammate's, in a new chat.
    Teammate {
        agent: AgentId,
        task: String,
        artifact: Option<String>,
    },
    /// `chat: origin`: the turn runs in the chat that the event started, with that chat's agent.
    Origin { task: Option<String> },
}

/// `with` as the file has it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct With {
    chat: Option<Chat>,
    agent: Option<AgentId>,
    task: Option<String>,
    artifact: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Chat {
    Origin,
}

impl AgentTurnWith {
    pub fn read(step: &StepDef) -> Result<Self, String> {
        let with: With = serde_json::from_value(step.with.clone()).map_err(|e| e.to_string())?;
        let empty = |text: &str| text.trim().is_empty();
        match with {
            With {
                chat: Some(Chat::Origin),
                agent: None,
                task,
                artifact: None,
            } => {
                if task.as_deref().is_some_and(empty) {
                    return Err("`task` must not be empty: leave it out instead".into());
                }
                Ok(Self::Origin { task })
            }
            With { chat: Some(_), .. } => Err(
                "`chat: origin` takes only a `task`: the turn is of the agent of that chat".into(),
            ),
            With {
                chat: None,
                agent: Some(agent),
                task: Some(task),
                artifact,
            } => {
                if empty(agent.as_str()) || empty(&task) {
                    return Err("`agent` and `task` must not be empty".into());
                }
                Ok(Self::Teammate {
                    agent,
                    task,
                    artifact,
                })
            }
            _ => Err("a step needs an `agent` and a `task`, or `chat: origin`".into()),
        }
    }
}

/// Why a run that a chat started has no `chat: origin`.
pub(super) const ORIGIN_OF_AN_EVENT: &str =
    "`chat: origin` is only for a workflow that an event starts";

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
        // Before the turn. A failed look can follow a restart, whose turn may have acted.
        if let Some(agent) = self.missing_agent(ctx, &with).map_err(may_have_acted)? {
            // Deleted, or renamed since the run started: its steps have the old id.
            bail!("this space has no agent `{agent}`");
        }
        let (outcome, text) = self.end_of_turn(ctx, &with).await.map_err(may_have_acted)?;
        match outcome {
            RunOutcome::Succeeded => Ok(StepOutcome::Done(text)),
            _ => bail!("{}: {text}", outcome.as_str()),
        }
    }

    /// An agent that the step's turn needs and that the space does not have. A chat that is gone is for
    /// `end_of_turn` to say.
    fn missing_agent(&self, ctx: &StepContext, with: &AgentTurnWith) -> Result<Option<AgentId>> {
        let storage = &self.turns.storage;
        let Some((space_id, chat)) = origin_of(storage, ctx.origin.as_deref())? else {
            return Ok(None);
        };
        let teammate = match with {
            AgentTurnWith::Teammate { agent, .. } => Some(agent),
            AgentTurnWith::Origin { .. } => None,
        };
        storage.missing_agent_of_step(&space_id, &chat, teammate)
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
        let event = event_of(ctx.origin.as_deref(), &ctx.input)?;
        let source = event.as_ref().map(|event| OutsideSource {
            service: event.event.extension.clone(),
            sender: event.from.clone(),
        });
        let request_id = request_of(ctx.key());
        // Opened before the first look at the database, so that no end is missed.
        let mut events = storage.event_streams.subscribe(&space_id);
        let started = loop {
            // In place, with no await before the turn is queued under the key: once the engine
            // has dropped this future, no turn starts, and `cancel` finds one that did.
            let started = match &with {
                AgentTurnWith::Teammate {
                    agent,
                    task,
                    artifact,
                } => {
                    // What an event brought, and what other steps made of it, is no part of
                    // the task.
                    let (task, about) = match source {
                        Some(_) => (task.clone(), about(ctx)),
                        None => (task_of(task, ctx), String::new()),
                    };
                    let turn = TeammateTurn {
                        agent,
                        task: &task,
                        outside: source.as_ref().map(|source| OutsideText {
                            source,
                            text: &about,
                        }),
                        artifact: artifact.as_deref(),
                        from_thread_id: &origin,
                        parent: None,
                        request_id: &request_id,
                    };
                    start_teammate_turn(&self.turns, &space_id, turn)?
                }
                AgentTurnWith::Origin { task } => {
                    let (event, source) = event
                        .as_ref()
                        .zip(source.as_ref())
                        .context(ORIGIN_OF_AN_EVENT)?;
                    let turn = OutsideTurn {
                        thread_id: &origin,
                        task: task.as_deref(),
                        message: OutsideText {
                            source,
                            text: &event.text,
                        },
                        posted_as: &outside_message_id(&origin, &source.service, &event.id),
                        prompt: &format!("{}{}", event.text, results_of(ctx)),
                        request_id: &request_id,
                    };
                    start_outside_turn(&self.turns, &space_id, turn)?
                }
            };
            if let Some(started) = started {
                break started;
            }
            // The space runs as many teammates as it may, or the chat of the event is busy. A
            // turn that ends frees either.
            a_turn_ended(&mut events, storage, &space_id).await;
        };
        self.ended(&mut events, &space_id, &request_id, &started.run_id)
            .await?;
        result_of(storage, &space_id, &started.run_id, usize::MAX)
    }

    /// Waits until the step's turn has ended. `events` was opened before this looks at the
    /// database, so no end is missed. A turn that is gone will never end: an error.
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
    /// has ended. The turn is found by its request alone, in whichever space it is: a stopped run
    /// does not keep its chat, so the chat may be gone by now.
    async fn stop(&self, ctx: &StepContext) -> Result<()> {
        let storage = &self.turns.storage;
        let request_id = request_of(ctx.key());
        let mut found = None;
        for space in storage.list_spaces()? {
            if let Some(started) = storage.teammate_turn_of_request(&space.id, &request_id)? {
                found = Some((space.id, started));
                break;
            }
        }
        let Some((space_id, started)) = found else {
            return Ok(());
        };
        let mut events = storage.event_streams.subscribe(&space_id);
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
    format!("{}\n\n{}", task.trim(), about(ctx))
        .trim()
        .to_string()
}

/// What the run is about, and what the steps before said.
fn about(ctx: &StepContext) -> String {
    let input = match &ctx.input {
        Value::Null => String::new(),
        Value::String(input) => input.trim().to_string(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    };
    let input = match input.is_empty() {
        true => String::new(),
        false => format!("Input:\n{input}"),
    };
    format!("{input}{}", results_of(ctx)).trim().to_string()
}

/// What each step before said, below what stands before it.
fn results_of(ctx: &StepContext) -> String {
    let mut text = String::new();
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
            // The streams end when the server stops.
            Err(RecvError::Closed) => {
                *events = storage.event_streams.subscribe(space_id);
                return;
            }
        }
    }
}
