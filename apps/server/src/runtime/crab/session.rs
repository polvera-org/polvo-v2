use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use futures_util::future::{BoxFuture, FutureExt};
use sandcrab_agent::catalog::unwrap_tool_call;
use sandcrab_agent::engine::budget::limit_of;
use sandcrab_agent::engine::{self, EngineHandle, EventKind, Events, TurnOutcome};
use serde_json::{Value, json};
use tokio::sync::watch;
use tokio::task::JoinSet;
use tracing::{info, warn};

use crate::runtime::crab::CrabRuntimeServices;
use crate::runtime::steers::{OpenSteers, Steer};
use crate::runtime::tools::execute_turn_tool;
use crate::runtime::turn_output::TurnOutput;
use crate::runtime::{RuntimeEvent, Steered, TurnRequest};
use crate::sandbox::SpaceSandboxSpawner;
use crate::types::{RunError, RunOutcome};

/// How long a sandbox may take to stop. Docker first gives its processes time to end.
pub const SANDBOX_STOP_LIMIT: Duration = Duration::from_secs(30);

/// Model requests in one Crab turn. Long tasks need many; Sandcrab alone stops after 100.
pub const MAX_MODEL_STEPS: u32 = 1000;
/// How long one turn may work. Sandcrab only stops a turn that repeats the very same round, so
/// this is what ends one that goes in wider circles.
pub const TURN_TIME_LIMIT: Duration = Duration::from_secs(6 * 60 * 60);

const KEPT: &str = "Its work so far is kept: send a message to go on.";

#[derive(Clone)]
pub struct TurnExecutionContext {
    pub turn: TurnRequest,
    /// The signal of the turn's run: a tool that waits stops with the turn.
    pub cancel: watch::Receiver<bool>,
    pub provider: String,
    pub account_alias: String,
    pub served_model: String,
    pub space_root: Option<PathBuf>,
    pub services: Option<CrabRuntimeServices>,
}

/// How a turn ended, and whether its sandbox is known to have stopped.
pub struct TurnResult {
    pub outcome: RunOutcome,
    pub error: Option<RunError>,
    pub sandbox_stopped: bool,
}

impl TurnResult {
    pub fn new(outcome: RunOutcome, error: Option<RunError>) -> Self {
        Self {
            outcome,
            error,
            sandbox_stopped: false,
        }
    }

    /// The turn failed before it had a sandbox.
    pub fn not_started(code: &str, err: impl std::fmt::Display) -> Self {
        Self {
            sandbox_stopped: true,
            ..Self::failed(code, err.to_string())
        }
    }

    pub fn failed(code: &str, message: String) -> Self {
        let code = code.to_string();
        Self::new(RunOutcome::Failed, Some(RunError { code, message }))
    }
}

/// A call of a Polvo tool that has returned: its id, its output, and whether that is an error.
type CallerToolEnd = (String, Value, bool);

struct TurnState<'a> {
    output: TurnOutput<'a>,
    /// The Polvo tools that are at work. Each runs on a thread of its own, so the calls of one
    /// round run side by side, and none uses up the time that Sandcrab gives the next.
    calls: JoinSet<CallerToolEnd>,
    /// The calls of Polvo tools whose end Sandcrab has not said yet. It says one when it takes
    /// the answer or gives up on the call. The chat gets only the end that the tool itself had.
    caller_calls: HashSet<String>,
    last_error: Option<String>,
}

impl TurnState<'_> {
    fn stopped_early(&mut self) -> TurnResult {
        let message = self.last_error.take().unwrap_or_else(|| {
            "Session event stream closed before emitting TurnFinished".to_string()
        });
        TurnResult::failed("runtime_stopped", message)
    }
}

/// Offers a text to the running turn and passes the answer on.
async fn offer(handle: &EngineHandle, steer: Steer) {
    let steered = match handle.steer(steer.text).await {
        Ok(engine::Steered::Taken) => Steered::Taken,
        // An error says that the session is over.
        Ok(engine::Steered::NotTaken) | Err(_) => Steered::NotTaken,
    };
    let _ = steer.reply.send(steered);
}

/// Forward events until the turn ends. The session is still open afterwards. No Polvo tool of
/// the turn is at work any more then: a cancelled turn stops its actions, and this waits until
/// they and their sandboxes are gone.
pub async fn drain_turn_events(
    ctx: &TurnExecutionContext,
    handle: &EngineHandle,
    events: &mut Events,
    mut steers: OpenSteers,
    output: TurnOutput<'_>,
) -> TurnResult {
    let mut state = TurnState {
        output,
        calls: JoinSet::new(),
        caller_calls: HashSet::new(),
        last_error: None,
    };
    let mut result = None;
    let mut offered: Option<BoxFuture<'_, ()>> = None;
    while result.is_none() {
        tokio::select! {
            // The session takes a text at the end of a step: the events of that step come first in
            // the chat.
            biased;
            event = events.recv() => {
                let Some(event) = event else { break };
                result = handle_event(ctx, event.kind, &mut state).await;
            }
            Some(end) = state.calls.join_next() => {
                finish_caller_tool(handle, end, &mut state).await;
            }
            () = async { offered.as_mut().expect("there is one").await }, if offered.is_some() => {
                offered = None;
            }
            Some(steer) = steers.next(), if offered.is_none() => {
                offered = Some(offer(handle, steer).boxed());
            }
        }
    }
    while let Some(end) = state.calls.join_next().await {
        finish_caller_tool(handle, end, &mut state).await;
    }
    // The session says that it did not take a text only after it has ended the turn.
    if let Some(offered) = offered {
        offered.await;
    }
    state.output.finish_message().await;
    result.unwrap_or_else(|| state.stopped_early())
}

async fn handle_event(
    ctx: &TurnExecutionContext,
    kind: EventKind,
    state: &mut TurnState<'_>,
) -> Option<TurnResult> {
    match kind {
        EventKind::SandboxReady { info } => {
            info!(
                run_id = %ctx.turn.run_id,
                sandbox_id = %info.id,
                backend = %info.backend,
                template = %info.template,
                spawn_ms = info.spawn.as_millis() as u64,
                "sandbox ready"
            );
        }
        EventKind::SandboxFailed { message } => {
            warn!(run_id = %ctx.turn.run_id, error = %message, "sandbox failed");
            state.last_error = Some(message);
        }
        EventKind::TextDelta { text } => state.output.text(text).await,
        EventKind::BlockFinished { kind } if kind == "text" => {
            state.output.finish_message().await;
        }
        EventKind::ToolCallStarted { id, name, input } => {
            // A tool that is not in the model's list is run through `tool_call`.
            let (name, input) = unwrap_tool_call(&name, &input);
            state.output.tool_started(&id, &name, &input).await;
        }
        EventKind::ToolCallWaiting { id, name, input } => {
            state.output.tool_started(&id, &name, &input).await;
            state.caller_calls.insert(id.clone());
            let ctx = ctx.clone();
            state.calls.spawn(async move {
                // A tool may commit to the space repo, and `run_action` waits for its action.
                let tool = move || run_caller_tool(&ctx, &name, &input);
                let (output, is_error) =
                    tokio::task::spawn_blocking(tool)
                        .await
                        .unwrap_or_else(|err| {
                            (json!({ "ok": false, "output": err.to_string() }), true)
                        });
                (id, output, is_error)
            });
        }
        EventKind::ToolCallFinished { outcome, .. } if state.caller_calls.remove(&outcome.id) => {}
        EventKind::ToolCallFinished { outcome, .. } => {
            let images = outcome
                .image
                .iter()
                .map(|image| image.data.clone())
                .collect();
            state
                .output
                .tool_finished(&outcome.id, outcome.is_error, &outcome.output, images)
                .await;
        }
        EventKind::Usage { usage, .. } => state.output.usage(&ctx.served_model, &usage).await,
        EventKind::Error { message } => {
            warn!(run_id = %ctx.turn.run_id, error = %message, "engine error");
            state.last_error = Some(message);
        }
        EventKind::TurnFinished { outcome, usage, .. } => {
            state.output.finish_message().await;
            if !state.output.has_usage() && (usage.prompt_tokens() > 0 || usage.output_tokens > 0) {
                state
                    .output
                    .send(RuntimeEvent::RunUsage {
                        input_tokens: usage.prompt_tokens(),
                        output_tokens: usage.output_tokens,
                    })
                    .await;
            }
            // Sandcrab itself ends a turn as lost when its sandbox is gone. The connection to one
            // command can also be lost: that is a result for the model, which can go on.
            let (outcome, error) = map_turn_outcome(outcome, state.last_error.take());
            return Some(TurnResult::new(outcome, error));
        }
        EventKind::Closed { .. } => return Some(state.stopped_early()),
        _ => {}
    }
    None
}

fn run_caller_tool(ctx: &TurnExecutionContext, name: &str, input: &Value) -> (Value, bool) {
    let (Some(space_root), Some(svc)) = (&ctx.space_root, &ctx.services) else {
        return (
            json!({ "ok": false, "output": "Scoped workspace tools require a Git space." }),
            true,
        );
    };
    let (turn, services) = (&ctx.turn, svc.for_tools());
    let res = execute_turn_tool(turn, space_root, services, &ctx.cancel, name, input);
    (res.output, res.is_error)
}

/// Gives the model what a Polvo tool returned. The model does not get it when Sandcrab has
/// given up on the call or the turn is over; the chat shows it in every case.
async fn finish_caller_tool(
    handle: &EngineHandle,
    end: Result<CallerToolEnd, tokio::task::JoinError>,
    state: &mut TurnState<'_>,
) {
    // The task only waits for the tool's thread, so it does not fail.
    let Ok((id, output, is_error)) = end else {
        return;
    };
    let _ = handle.submit_tool_result(&id, output.clone(), is_error);
    state
        .output
        .tool_finished(&id, is_error, &output, Vec::new())
        .await;
}

/// True when the sandbox is known to be gone. The session gives up on a slow stop after a few
/// seconds, so this waits for the sandbox itself.
pub async fn wait_for_stop(events: &mut Events, spawner: &SpaceSandboxSpawner) -> bool {
    let stop = async {
        while let Some(event) = events.recv().await {
            if matches!(event.kind, EventKind::Closed { .. }) {
                break;
            }
        }
        spawner.stop().await
    };
    let error = match tokio::time::timeout(SANDBOX_STOP_LIMIT, stop).await {
        Ok(Ok(())) => return true,
        Ok(Err(error)) => error,
        Err(late) => late.into(),
    };
    warn!(%error, "the sandbox may still be running");
    false
}

pub fn map_turn_outcome(
    outcome: TurnOutcome,
    last_error: Option<String>,
) -> (RunOutcome, Option<RunError>) {
    match outcome {
        TurnOutcome::Done => (RunOutcome::Succeeded, None),
        TurnOutcome::Interrupted => (RunOutcome::Cancelled, None),
        TurnOutcome::SandboxLost(msg) => (
            RunOutcome::SandboxLost,
            Some(RunError {
                code: "sandbox_lost".to_string(),
                // Sandcrab also ends a turn this way when the sandbox could not start.
                message: format!(
                    "The agent could not use its sandbox: {msg}. Its work so far is kept: check that Docker is running, then send a message to go on."
                ),
            }),
        ),
        TurnOutcome::Failed(msg) => (
            RunOutcome::Failed,
            Some(RunError {
                code: "turn_failed".to_string(),
                message: if msg.trim().is_empty() {
                    last_error.unwrap_or_else(|| "Model turn failed".to_string())
                } else {
                    msg
                },
            }),
        ),
        TurnOutcome::MaxTurns => (
            RunOutcome::Failed,
            Some(RunError {
                code: "max_turns".to_string(),
                message: format!("The agent reached the limit of model steps in one turn. {KEPT}"),
            }),
        ),
        TurnOutcome::Refused => (
            RunOutcome::Failed,
            Some(RunError {
                code: "refused".to_string(),
                message: "Model refused the request".to_string(),
            }),
        ),
        TurnOutcome::ContextFull(msg) => (
            RunOutcome::Failed,
            Some(RunError {
                code: "context_full".to_string(),
                message: msg,
            }),
        ),
        TurnOutcome::BudgetExceeded(msg) => (
            RunOutcome::Failed,
            Some(RunError {
                code: "budget_exceeded".to_string(),
                message: if limit_of(&msg) == Some("wall_time") {
                    format!(
                        "The agent worked for {} hours in one turn, which is the limit. {KEPT}",
                        TURN_TIME_LIMIT.as_secs() / 3600
                    )
                } else {
                    msg
                },
            }),
        ),
        TurnOutcome::LoopDetected(msg) => (
            RunOutcome::Failed,
            Some(RunError {
                code: "loop_detected".to_string(),
                message: format!("The agent was going in circles: {msg}. {KEPT}"),
            }),
        ),
    }
}

#[cfg(test)]
mod tests {
    use sandcrab_agent::engine::TurnOutcome;

    use super::map_turn_outcome;

    #[test]
    fn a_turn_stopped_for_its_length_says_so_in_plain_words() {
        let wall = "wall_time: this prompt has run for 21600 s (the cap is 21600 s)";
        let (_, error) = map_turn_outcome(TurnOutcome::BudgetExceeded(wall.into()), None);
        let error = error.unwrap();
        assert!(error.is_own_stop());
        assert_eq!(
            error.message,
            "The agent worked for 6 hours in one turn, which is the limit. Its work so far is kept: send a message to go on."
        );
        // Every harness has its own number of steps, so none is named.
        let (_, error) = map_turn_outcome(TurnOutcome::MaxTurns, None);
        assert_eq!(
            error.unwrap().message,
            "The agent reached the limit of model steps in one turn. Its work so far is kept: send a message to go on."
        );
        let (_, error) = map_turn_outcome(TurnOutcome::BudgetExceeded("retries: 20".into()), None);
        assert_eq!(error.unwrap().message, "retries: 20");
    }

    #[test]
    fn a_loop_is_explained_once_with_what_happened() {
        let round = "the same tool call (bash) with the same input returned the same result 8 times in a row";
        let (_, error) = map_turn_outcome(TurnOutcome::LoopDetected(round.into()), None);
        let error = error.unwrap();
        assert!(error.is_own_stop());
        assert_eq!(
            error.message,
            "The agent was going in circles: the same tool call (bash) with the same input returned the same result 8 times in a row. Its work so far is kept: send a message to go on."
        );
    }

    #[test]
    fn a_sandbox_that_never_started_is_not_called_lost() {
        for why in [
            "failed to start the sandbox: backend `docker` failed: client error (Connect)",
            "the sandbox has been destroyed",
        ] {
            let (_, error) = map_turn_outcome(TurnOutcome::SandboxLost(why.into()), None);
            assert_eq!(
                error.unwrap().message,
                format!(
                    "The agent could not use its sandbox: {why}. Its work so far is kept: check that Docker is running, then send a message to go on."
                )
            );
        }
    }
}
