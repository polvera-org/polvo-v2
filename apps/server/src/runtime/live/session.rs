use std::path::PathBuf;
use std::time::Duration;

use sandcrab_agent::engine::{EngineHandle, EventKind, Events, TurnOutcome};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tracing::{info, warn};
use uuid::Uuid;

use crate::events::EventHub;
use crate::proposals::{WorkingCopy, reconcile_working_copy};
use crate::runtime::RuntimeEvent;
use crate::runtime::tools::{ScopedToolExtras, execute_scoped_tool_with};
use crate::storage::Storage;
use crate::types::{RunError, RunOutcome, UsageRecord};
use crate::wiki::WikiIndexManager;

pub struct TurnExecutionContext {
    pub space_id: String,
    pub agent_id: String,
    pub thread_id: String,
    pub run_id: String,
    pub provider: String,
    pub account_alias: String,
    pub served_model: String,
    pub space_root: Option<PathBuf>,
    pub wiki_index: Option<WikiIndexManager>,
    pub storage: Option<Storage>,
    pub hub: Option<EventHub>,
    pub working_copy: Option<WorkingCopy>,
}

struct TurnState {
    current_msg_id: Option<String>,
    current_msg_text: String,
    total_input_tokens: u64,
    total_output_tokens: u64,
    usage_seq: u64,
    saw_usage: bool,
    emitted_terminal: bool,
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
            emitted_terminal: false,
            last_error: None,
            sandbox_transport_lost: None,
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

pub async fn drain_turn_events(
    ctx: &TurnExecutionContext,
    handle: &EngineHandle,
    events: &mut Events,
    sink: &mpsc::Sender<RuntimeEvent>,
) {
    let mut state = TurnState::new();

    while let Some(event) = events.recv().await {
        if handle_event(ctx, handle, event.kind, &mut state, sink).await {
            break;
        }
    }

    state.flush_message(sink).await;
    reconcile_turn_working_copy(ctx).await;

    if !state.emitted_terminal {
        let _ = sink
            .send(RuntimeEvent::RunFinished {
                outcome: RunOutcome::Failed,
                error: Some(RunError {
                    code: "runtime_stopped".to_string(),
                    message: state.last_error.unwrap_or_else(|| {
                        "Session event stream closed before emitting TurnFinished".to_string()
                    }),
                }),
            })
            .await;
    }
}

async fn handle_event(
    ctx: &TurnExecutionContext,
    handle: &EngineHandle,
    kind: EventKind,
    state: &mut TurnState,
    sink: &mpsc::Sender<RuntimeEvent>,
) -> bool {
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
                .send(RuntimeEvent::UsageRecorded(UsageRecord {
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
                }))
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
            if !state.emitted_terminal {
                state.emitted_terminal = true;
                let effective_outcome = match (outcome, state.sandbox_transport_lost.take()) {
                    (TurnOutcome::Done, Some(msg)) => TurnOutcome::SandboxLost(msg),
                    (other, _) => other,
                };
                let (run_outcome, run_error) =
                    map_turn_outcome(effective_outcome, state.last_error.take());
                let _ = sink
                    .send(RuntimeEvent::RunFinished {
                        outcome: run_outcome,
                        error: run_error,
                    })
                    .await;
            }
            let _ = handle.close();
        }
        EventKind::Closed {
            sandbox,
            destroy_error,
        } => {
            if let Some(err) = destroy_error {
                warn!(
                    run_id = %ctx.run_id,
                    sandbox = ?sandbox,
                    error = %err,
                    "sandbox destroy reported an error during close"
                );
            }
            return true;
        }
        _ => {}
    }
    false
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

    reconcile_turn_working_copy(ctx).await;

    let (output, is_error) = match (&ctx.space_root, &ctx.wiki_index) {
        (Some(space_root), Some(wiki_index)) => {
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
                    hub: ctx.hub.as_ref(),
                    runtime: crate::plans::installed_plan_runtime(),
                },
            );
            (res.output, res.is_error)
        }
        _ => (
            json!({ "ok": false, "output": "Scoped workspace tools require a Git space." }),
            true,
        ),
    };

    let _ = handle.submit_tool_result(id, output.clone(), is_error);
    let _ = sink
        .send(RuntimeEvent::ToolFinished {
            tool_call_id: id.to_string(),
            is_error,
            summary: summarize_tool_output(&output),
        })
        .await;
}

async fn publish_created_proposal(
    ctx: &TurnExecutionContext,
    storage: &Storage,
    proposal_id: &str,
) {
    let Ok(Some(proposal)) = storage.store().get_proposal(&ctx.space_id, proposal_id) else {
        return;
    };
    let Ok(Some(env)) = crate::proposals::record_proposal_created(storage, &proposal) else {
        return;
    };
    if let Some(hub) = &ctx.hub {
        hub.publish(env).await;
    }
}

pub(super) async fn reconcile_turn_working_copy(ctx: &TurnExecutionContext) {
    let (Some(storage), Some(space_root), Some(copy)) =
        (&ctx.storage, &ctx.space_root, &ctx.working_copy)
    else {
        return;
    };
    if let Ok(report) = reconcile_working_copy(
        storage,
        &ctx.space_id,
        space_root,
        copy,
        Some(&ctx.thread_id),
        Some(&ctx.run_id),
    ) {
        for proposal_id in report.proposed {
            publish_created_proposal(ctx, storage, &proposal_id).await;
        }
    }
}

pub async fn wait_for_closed(events: &mut Events) {
    let wait = tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(ev) = events.recv().await {
            if matches!(ev.kind, EventKind::Closed { .. }) {
                break;
            }
        }
    })
    .await;
    if wait.is_err() {
        warn!("timed out waiting for EventKind::Closed during session teardown");
    }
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
