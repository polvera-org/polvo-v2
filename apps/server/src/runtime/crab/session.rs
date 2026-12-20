use std::path::PathBuf;
use std::time::Duration;

use sandcrab_agent::engine::{EngineHandle, EventKind, Events, TurnOutcome};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tracing::{info, warn};
use uuid::Uuid;

use crate::runtime::RuntimeEvent;
use crate::runtime::plan_tools::PlanCaller;
use crate::runtime::tools::{ScopedToolExtras, execute_scoped_tool_with};
use crate::storage::Storage;
use crate::types::{AgentId, RunError, RunId, RunOutcome, SpaceId, ThreadId, UsageRecord};
use crate::wiki::WikiIndexManager;

/// How long a sandbox may take to stop. Docker first gives its processes time to end.
pub const SANDBOX_STOP_LIMIT: Duration = Duration::from_secs(30);

#[derive(Clone)]
pub struct TurnExecutionContext {
    pub space_id: SpaceId,
    pub agent_id: AgentId,
    pub thread_id: ThreadId,
    pub run_id: RunId,
    pub provider: String,
    pub account_alias: String,
    pub served_model: String,
    pub space_root: Option<PathBuf>,
    pub wiki_index: Option<WikiIndexManager>,
    pub storage: Option<Storage>,
    pub plans: Option<PlanCaller>,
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

struct TurnState {
    current_msg_id: Option<String>,
    current_msg_text: String,
    total_input_tokens: u64,
    total_output_tokens: u64,
    usage_seq: u64,
    saw_usage: bool,
    last_error: Option<String>,
    sandbox_transport_lost: Option<String>,
}

impl TurnState {
    fn new() -> Self {
        Self {
            current_msg_id: None,
            current_msg_text: String::new(),
            total_input_tokens: 0,
            total_output_tokens: 0,
            usage_seq: 0,
            saw_usage: false,
            last_error: None,
            sandbox_transport_lost: None,
        }
    }

    fn stopped_early(&mut self, sandbox_stopped: bool) -> TurnResult {
        let message = self.last_error.take().unwrap_or_else(|| {
            "Session event stream closed before emitting TurnFinished".to_string()
        });
        TurnResult {
            sandbox_stopped,
            ..TurnResult::failed("runtime_stopped", message)
        }
    }

    async fn flush_message(&mut self, sink: &mpsc::Sender<RuntimeEvent>) {
        if let Some(msg_id) = self.current_msg_id.take() {
            let text = std::mem::take(&mut self.current_msg_text);
            let _ = sink
                .send(RuntimeEvent::MessageCompleted {
                    message_id: msg_id,
                    text,
                })
                .await;
        }
    }
}

/// Forward events until the turn ends. The session is still open afterwards.
pub async fn drain_turn_events(
    ctx: &TurnExecutionContext,
    handle: &EngineHandle,
    events: &mut Events,
    sink: &mpsc::Sender<RuntimeEvent>,
) -> TurnResult {
    let mut state = TurnState::new();
    let mut result = None;
    while result.is_none()
        && let Some(event) = events.recv().await
    {
        result = handle_event(ctx, handle, event.kind, &mut state, sink).await;
    }
    state.flush_message(sink).await;
    result.unwrap_or_else(|| state.stopped_early(false))
}

async fn handle_event(
    ctx: &TurnExecutionContext,
    handle: &EngineHandle,
    kind: EventKind,
    state: &mut TurnState,
    sink: &mpsc::Sender<RuntimeEvent>,
) -> Option<TurnResult> {
    match kind {
        EventKind::SandboxReady { info } => {
            info!(
                run_id = %ctx.run_id,
                sandbox_id = %info.id,
                backend = %info.backend,
                template = %info.template,
                spawn_ms = info.spawn.as_millis() as u64,
                "sandbox ready"
            );
        }
        EventKind::SandboxFailed { message } => {
            warn!(run_id = %ctx.run_id, error = %message, "sandbox failed");
            state.last_error = Some(message);
        }
        EventKind::TextDelta { text } => {
            let msg_id = match state.current_msg_id.clone() {
                Some(id) => id,
                None => {
                    let id = format!("msg_{}", Uuid::new_v4().simple());
                    let _ = sink
                        .send(RuntimeEvent::MessageCreated {
                            message_id: id.clone(),
                            role: "assistant".to_string(),
                            text: String::new(),
                        })
                        .await;
                    state.current_msg_id = Some(id.clone());
                    id
                }
            };
            state.current_msg_text.push_str(&text);
            let _ = sink
                .send(RuntimeEvent::MessageDelta {
                    message_id: msg_id,
                    text,
                })
                .await;
        }
        EventKind::BlockFinished { kind } if kind == "text" => {
            state.flush_message(sink).await;
        }
        EventKind::ToolCallStarted { id, name, input } => {
            state.flush_message(sink).await;
            let summary = summarize_tool_input(&name, &input);
            let _ = sink
                .send(RuntimeEvent::ToolStarted {
                    tool_call_id: id,
                    name,
                    summary,
                })
                .await;
        }
        EventKind::ToolCallWaiting { id, name, input } => {
            state.flush_message(sink).await;
            dispatch_caller_tool(ctx, handle, &id, &name, &input, sink).await;
        }
        EventKind::ToolCallFinished { outcome, .. } => {
            if outcome.is_error
                && let Some(err_msg) = detect_sandbox_transport_loss(&outcome.output)
            {
                warn!(run_id = %ctx.run_id, error = %err_msg, "sandbox transport lost during tool call");
                state.sandbox_transport_lost = Some(err_msg);
            }
            let summary = summarize_tool_output(&outcome.output);
            let _ = sink
                .send(RuntimeEvent::ToolFinished {
                    tool_call_id: outcome.id.clone(),
                    is_error: outcome.is_error,
                    summary,
                })
                .await;
        }
        EventKind::Usage { usage, .. } => {
            state.saw_usage = true;
            state.usage_seq += 1;
            state.total_input_tokens += usage.prompt_tokens();
            state.total_output_tokens += usage.output_tokens;
            let _ = sink
                .send(RuntimeEvent::UsageRecorded(Box::new(UsageRecord {
                    dedupe_key: format!("{}:resp:{}", ctx.run_id, state.usage_seq),
                    space_id: ctx.space_id.clone(),
                    agent_id: ctx.agent_id.clone(),
                    thread_id: ctx.thread_id.clone(),
                    run_id: ctx.run_id.clone(),
                    provider: ctx.provider.clone(),
                    account_alias: ctx.account_alias.clone(),
                    served_model: ctx.served_model.clone(),
                    input_tokens: usage.prompt_tokens(),
                    output_tokens: usage.output_tokens,
                    cache_read_tokens: usage.cache_read_input_tokens,
                    cache_write_tokens: usage.cache_creation_input_tokens,
                    cost_nanousd: usage.cost_nanousd.map(|c| c as i64),
                    cost_provenance: if usage.cost_nanousd.is_some() {
                        "reported".to_string()
                    } else {
                        "unknown".to_string()
                    },
                    created_at: chrono::Utc::now()
                        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                })))
                .await;
            let _ = sink
                .send(RuntimeEvent::RunUsage {
                    input_tokens: state.total_input_tokens,
                    output_tokens: state.total_output_tokens,
                })
                .await;
        }
        EventKind::Error { message } => {
            warn!(run_id = %ctx.run_id, error = %message, "engine error");
            state.last_error = Some(message);
        }
        EventKind::TurnFinished { outcome, usage, .. } => {
            state.flush_message(sink).await;
            let final_input = usage.prompt_tokens().max(state.total_input_tokens);
            let final_output = usage.output_tokens.max(state.total_output_tokens);
            if !state.saw_usage && (final_input > 0 || final_output > 0) {
                let _ = sink
                    .send(RuntimeEvent::RunUsage {
                        input_tokens: final_input,
                        output_tokens: final_output,
                    })
                    .await;
            }
            let effective_outcome = match (outcome, state.sandbox_transport_lost.take()) {
                (TurnOutcome::Done, Some(msg)) => TurnOutcome::SandboxLost(msg),
                (other, _) => other,
            };
            let (outcome, error) = map_turn_outcome(effective_outcome, state.last_error.take());
            return Some(TurnResult::new(outcome, error));
        }
        EventKind::Closed { destroy_error, .. } => {
            return Some(state.stopped_early(destroy_error.is_none()));
        }
        _ => {}
    }
    None
}

fn run_caller_tool(ctx: &TurnExecutionContext, name: &str, input: &Value) -> (Value, bool) {
    let (Some(space_root), Some(wiki_index)) = (&ctx.space_root, &ctx.wiki_index) else {
        return (
            json!({ "ok": false, "output": "Scoped workspace tools require a Git space." }),
            true,
        );
    };
    let res = execute_scoped_tool_with(
        &ctx.space_id,
        space_root,
        &ctx.agent_id,
        wiki_index,
        name,
        input,
        ScopedToolExtras {
            storage: ctx.storage.as_ref(),
            thread_id: Some(&ctx.thread_id),
            run_id: Some(&ctx.run_id),
            plans: ctx.plans.as_ref(),
        },
    );
    (res.output, res.is_error)
}

async fn dispatch_caller_tool(
    ctx: &TurnExecutionContext,
    handle: &EngineHandle,
    id: &str,
    name: &str,
    input: &Value,
    sink: &mpsc::Sender<RuntimeEvent>,
) {
    let summary = summarize_tool_input(name, input);
    let _ = sink
        .send(RuntimeEvent::ToolStarted {
            tool_call_id: id.to_string(),
            name: name.to_string(),
            summary,
        })
        .await;

    // A tool may commit to the space repo.
    let (tool_ctx, name, input) = (ctx.clone(), name.to_string(), input.clone());
    let (output, is_error) =
        tokio::task::spawn_blocking(move || run_caller_tool(&tool_ctx, &name, &input))
            .await
            .unwrap_or_else(|err| (json!({ "ok": false, "output": err.to_string() }), true));

    let _ = handle.submit_tool_result(id, output.clone(), is_error);
    let _ = sink
        .send(RuntimeEvent::ToolFinished {
            tool_call_id: id.to_string(),
            is_error,
            summary: summarize_tool_output(&output),
        })
        .await;
}

/// True when the sandbox is known to be gone.
pub async fn wait_for_closed(events: &mut Events) -> bool {
    let closed = async {
        while let Some(event) = events.recv().await {
            if let EventKind::Closed { destroy_error, .. } = event.kind {
                return destroy_error;
            }
        }
        Some("the session ended without a close event".to_string())
    };
    let problem = tokio::time::timeout(SANDBOX_STOP_LIMIT, closed)
        .await
        .unwrap_or_else(|_| Some("the session did not close in time".to_string()));
    if let Some(error) = &problem {
        warn!(%error, "the sandbox may still be running");
    }
    problem.is_none()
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
                message: format!(
                    "Sandbox was lost during execution: {msg}. Verify Docker is running and retry; Polvo never falls back to running commands on the host."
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
                message: "Turn reached maximum allowed model steps".to_string(),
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
                message: msg,
            }),
        ),
        TurnOutcome::LoopDetected(msg) => (
            RunOutcome::Failed,
            Some(RunError {
                code: "loop_detected".to_string(),
                message: msg,
            }),
        ),
    }
}

fn detect_sandbox_transport_loss(output: &Value) -> Option<String> {
    let err = output.get("error")?;
    let code = err.get("code").and_then(Value::as_str)?;
    if code == "transport_error" || code == "sandbox_unavailable" {
        let message = err
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("sandbox transport connection closed");
        return Some(message.to_string());
    }
    None
}

fn summarize_tool_input(name: &str, input: &Value) -> String {
    if let Some(cmd) = input.get("command").and_then(Value::as_str) {
        return truncate_str(cmd, 160);
    }
    if let Some(path) = input.get("path").and_then(Value::as_str) {
        return format!("{name} {}", truncate_str(path, 140));
    }
    truncate_str(&input.to_string(), 160)
}

fn summarize_tool_output(output: &Value) -> String {
    if let Some(err) = output
        .get("error")
        .and_then(|v| v.get("message"))
        .and_then(Value::as_str)
    {
        return truncate_str(err, 200);
    }
    if let Some(text) = output.get("output").and_then(Value::as_str)
        && !text.trim().is_empty()
    {
        return truncate_str(text.trim(), 200);
    }
    if let Some(stdout) = output.get("stdout").and_then(Value::as_str)
        && !stdout.trim().is_empty()
    {
        return truncate_str(stdout.trim(), 200);
    }
    if let Some(stderr) = output.get("stderr").and_then(Value::as_str)
        && !stderr.trim().is_empty()
    {
        return truncate_str(stderr.trim(), 200);
    }
    truncate_str(&output.to_string(), 200)
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let out: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{out}...")
    } else {
        out
    }
}
