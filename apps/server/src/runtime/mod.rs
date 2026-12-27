use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use async_trait::async_trait;
use sandcrab_agent::llm::Usage;
use serde_json::{Value, json};
use tokio::sync::{Mutex, mpsc};
use uuid::Uuid;

use crate::types::{
    AgentId, LimitWindow, RunError, RunId, RunOutcome, SpaceId, ThreadId, UsageRecord,
};

pub mod acp;
pub mod action_tool;
pub mod crab;
pub mod fallback;
pub mod handoff;
pub mod limits;
mod missed_messages;
pub mod prompt;
pub mod providers;
pub mod steers;
pub mod team_tools;
pub mod tools;
pub mod tools_bridge;
pub mod turn_context;
pub mod turn_output;
mod workbench_tools;
pub use acp::RoutedRuntime;
pub use crab::{CrabRuntime, CrabRuntimeConfig};
pub use fallback::FallbackRuntime;
pub use tools_bridge::ToolsBridge;
use turn_output::TurnOutput;

#[derive(Clone, Default)]
pub struct TurnRequest {
    pub space_id: SpaceId,
    pub agent_id: AgentId,
    pub thread_id: ThreadId,
    pub run_id: RunId,
    pub text: String,
    pub native_session_id: Option<String>,
    pub project_dir: String,
    pub readonly_dir: String,
    pub harness_override: Option<String>,
    pub model_override: Option<String>,
    pub account_override: Option<String>,
    pub delegate: Option<team_tools::Delegate>,
    pub start_workflow: Option<team_tools::StartWorkflow>,
    /// Turns true when the program of an action starts in this turn, in any attempt of it. Such
    /// a turn is not tried again by itself: the action may already have had its effect.
    pub ran_an_action: Arc<AtomicBool>,
}

#[derive(Debug, Clone)]
pub enum RuntimeEvent {
    RunStarted,
    MessageCreated {
        message_id: String,
        text: String,
    },
    MessageDelta {
        message_id: String,
        text: String,
    },
    MessageCompleted {
        message_id: String,
        text: String,
    },
    ToolStarted {
        tool_call_id: String,
        name: String,
        input: Value,
    },
    ToolFinished {
        tool_call_id: String,
        is_error: bool,
        output: String,
        /// The pictures that the agent got back, in base64. Nothing has checked them yet.
        images: Vec<String>,
    },
    RunUsage {
        input_tokens: u64,
        output_tokens: u64,
    },
    UsageRecorded(Box<UsageRecord>),
    /// What the provider said about the limits of the account.
    LimitsRead {
        provider: String,
        account_alias: String,
        windows: Vec<LimitWindow>,
    },
    NativeSessionUpdated {
        native_session_id: String,
    },
    RunFinished {
        outcome: RunOutcome,
        error: Option<RunError>,
    },
}

/// What became of a text that was offered to a running turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Steered {
    /// The agent has it, and goes on with it in the same turn.
    Taken,
    /// The agent does not have it. Also the answer when the harness cannot say: a text that comes
    /// twice is better than one that is lost.
    NotTaken,
}

#[async_trait]
pub trait Runtime: Send + Sync {
    async fn run_turn(&self, req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>);
    async fn cancel(&self, run_id: &RunId);

    /// Whether a running turn may take a text now. False for a harness that never does.
    fn can_steer(&self, _run_id: &RunId) -> bool {
        false
    }

    /// Offers a text to a running turn. The agent takes it between two of its steps, so the answer
    /// can take as long as its next tool calls. It is there at the latest when the turn ends.
    async fn steer(&self, _run_id: &RunId, _text: &str) -> Steered {
        Steered::NotTaken
    }
}

#[derive(Clone)]
pub struct ScriptedRuntime {
    delay: Duration,
    cancelled: Arc<Mutex<HashSet<RunId>>>,
}

impl ScriptedRuntime {
    pub fn new(delay_ms: u64) -> Self {
        Self {
            delay: Duration::from_millis(delay_ms),
            cancelled: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    async fn is_cancelled(&self, run_id: &RunId) -> bool {
        self.cancelled.lock().await.contains(run_id)
    }

    async fn clear_cancelled(&self, run_id: &RunId) {
        self.cancelled.lock().await.remove(run_id);
    }

    async fn sleep_or_cancel(&self, run_id: &RunId) -> bool {
        if self.delay.is_zero() {
            return self.is_cancelled(run_id).await;
        }
        let step = Duration::from_millis(10);
        let mut elapsed = Duration::ZERO;
        while elapsed < self.delay {
            if self.is_cancelled(run_id).await {
                return true;
            }
            let remaining = self.delay.saturating_sub(elapsed);
            let wait = remaining.min(step);
            tokio::time::sleep(wait).await;
            elapsed += wait;
        }
        self.is_cancelled(run_id).await
    }

    async fn finish_cancelled(
        &self,
        run_id: &RunId,
        sink: &mpsc::Sender<RuntimeEvent>,
        tool_call_id: Option<String>,
        message: Option<(String, String)>,
    ) {
        if let Some(tool_call_id) = tool_call_id {
            let _ = sink
                .send(RuntimeEvent::ToolFinished {
                    tool_call_id,
                    is_error: false,
                    output: "Cancelled during scripted tool call".to_string(),
                    images: Vec::new(),
                })
                .await;
        }
        if let Some((message_id, text)) = message {
            let _ = sink
                .send(RuntimeEvent::MessageCompleted { message_id, text })
                .await;
        }
        self.clear_cancelled(run_id).await;
        let _ = sink
            .send(RuntimeEvent::RunFinished {
                outcome: RunOutcome::Cancelled,
                error: None,
            })
            .await;
    }
}

#[async_trait]
impl Runtime for ScriptedRuntime {
    async fn run_turn(&self, req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>) {
        let run_id = req.run_id.clone();
        let _ = sink.send(RuntimeEvent::RunStarted).await;
        let assistant_msg_id = format!("msg_{}", Uuid::new_v4().simple());

        if self.sleep_or_cancel(&run_id).await {
            self.finish_cancelled(&run_id, &sink, None, None).await;
            return;
        }
        for call in scripted_calls(&req.text) {
            if !self.emit_scripted_tool(&run_id, &sink, call).await {
                return;
            }
        }
        emit_scripted_delegations(&req, &sink).await;
        emit_scripted_workflows(&req, &sink).await;
        if !self
            .emit_scripted_reply(&run_id, &sink, &assistant_msg_id, &req.text)
            .await
        {
            return;
        }
        emit_scripted_usage(&sink, &req).await;
        let session_id = req
            .native_session_id
            .unwrap_or_else(|| format!("scripted_sess_{}", req.thread_id));
        let _ = sink
            .send(RuntimeEvent::NativeSessionUpdated {
                native_session_id: session_id,
            })
            .await;
        self.clear_cancelled(&run_id).await;
        let _ = sink
            .send(RuntimeEvent::RunFinished {
                outcome: RunOutcome::Succeeded,
                error: None,
            })
            .await;
    }

    async fn cancel(&self, run_id: &RunId) {
        self.cancelled.lock().await.insert(run_id.clone());
    }
}

impl ScriptedRuntime {
    async fn emit_scripted_tool(
        &self,
        run_id: &RunId,
        sink: &mpsc::Sender<RuntimeEvent>,
        call: ScriptedCall,
    ) -> bool {
        let tool_call_id = format!("tool_{}", Uuid::new_v4().simple());
        let _ = sink
            .send(RuntimeEvent::ToolStarted {
                tool_call_id: tool_call_id.clone(),
                name: call.name.to_string(),
                input: call.input,
            })
            .await;
        if self.sleep_or_cancel(run_id).await {
            self.finish_cancelled(run_id, sink, Some(tool_call_id), None)
                .await;
            return false;
        }
        let _ = sink
            .send(RuntimeEvent::ToolFinished {
                tool_call_id,
                is_error: false,
                output: call.output.to_string(),
                images: call.images,
            })
            .await;
        true
    }

    async fn emit_scripted_reply(
        &self,
        run_id: &RunId,
        sink: &mpsc::Sender<RuntimeEvent>,
        message_id: &str,
        user_text: &str,
    ) -> bool {
        let _ = sink
            .send(RuntimeEvent::MessageCreated {
                message_id: message_id.to_string(),
                text: String::new(),
            })
            .await;
        let mut full_text = String::new();
        for chunk in scripted_reply_chunks(user_text) {
            if self.sleep_or_cancel(run_id).await {
                self.finish_cancelled(
                    run_id,
                    sink,
                    None,
                    Some((message_id.to_string(), full_text)),
                )
                .await;
                return false;
            }
            full_text.push_str(&chunk);
            let _ = sink
                .send(RuntimeEvent::MessageDelta {
                    message_id: message_id.to_string(),
                    text: chunk,
                })
                .await;
        }
        let _ = sink
            .send(RuntimeEvent::MessageCompleted {
                message_id: message_id.to_string(),
                text: full_text,
            })
            .await;
        true
    }
}

/// A wide and a tall PNG.
const SCRIPTED_SCREENSHOTS: [&str; 2] = [
    "iVBORw0KGgoAAAANSUhEUgAAADAAAAAbAgMAAABHB+ThAAAADFBMVEUvgO3ymUr69esoLDSZfQWYAAAAF0lEQVR42mP4jwQYiOQAwSoYGOXg4wAANNu5RzKWm7QAAAAASUVORK5CYII=",
    "iVBORw0KGgoAAAANSUhEUgAAABsAAAAwAgMAAACd0ekzAAAADFBMVEUvgO3ymUr69esoLDSZfQWYAAAAG0lEQVR42mP4DwZ/GIilV4HBihFPh4JBCKU0AMFo18tLISyLAAAAAElFTkSuQmCC",
];

struct ScriptedCall {
    name: &'static str,
    input: Value,
    output: &'static str,
    images: Vec<String>,
}

/// One look at the workspace. `screenshots 3` makes the agent look at 3 pictures after it.
fn scripted_calls(user_text: &str) -> Vec<ScriptedCall> {
    let count = user_text.trim().strip_prefix("screenshots ");
    let count: usize = count.and_then(|n| n.parse().ok()).unwrap_or(0);
    let mut calls = vec![ScriptedCall {
        name: "inspect_workspace",
        input: json!({ "description": "Scanning workspace metadata (scripted)" }),
        output: "Workspace ready (scripted)",
        images: Vec::new(),
    }];
    calls.extend((1..=count).map(|number| ScriptedCall {
        name: "file_read",
        input: json!({ "path": format!("/tmp/shot-{number}.png") }),
        output: "The picture is attached (scripted)",
        images: vec![SCRIPTED_SCREENSHOTS[(number - 1) % 2].to_string()],
    }));
    if let Some(path) = user_text.trim().strip_prefix("Work on the task ") {
        calls.push(ScriptedCall {
            name: "file_read",
            input: json!({ "path": path }),
            output: "The task (scripted)",
            images: Vec::new(),
        });
    }
    calls
}

/// Each line `delegate to ada: Review it` gives that task to a teammate, as `delegate_task` does.
async fn emit_scripted_delegations(req: &TurnRequest, sink: &mpsc::Sender<RuntimeEvent>) {
    let Some(delegate) = req.delegate.as_ref() else {
        return;
    };
    let lines = req
        .text
        .lines()
        .filter_map(|line| line.trim().strip_prefix("delegate to ")?.split_once(": "));
    for (agent, task) in lines {
        let tool_call_id = format!("tool_{}", Uuid::new_v4().simple());
        let started = RuntimeEvent::ToolStarted {
            tool_call_id: tool_call_id.clone(),
            name: "delegate_task".to_string(),
            input: json!({ "agent": agent, "task": task }),
        };
        let _ = sink.send(started).await;
        let outcome = team_tools::delegate_in_turn(
            delegate,
            team_tools::DelegatedTask {
                space_id: &req.space_id,
                caller: &req.agent_id,
                thread_id: &req.thread_id,
                run_id: &req.run_id,
                agent: &agent.into(),
                task,
                artifact: None,
            },
        );
        let finished = RuntimeEvent::ToolFinished {
            tool_call_id,
            is_error: outcome.is_error,
            output: outcome.output.to_string(),
            images: Vec::new(),
        };
        let _ = sink.send(finished).await;
    }
}

/// Each line `run workflow build-review: PR 12` starts that saved workflow with that input, as
/// `run_workflow` does.
async fn emit_scripted_workflows(req: &TurnRequest, sink: &mpsc::Sender<RuntimeEvent>) {
    let Some(start) = req.start_workflow.as_ref() else {
        return;
    };
    let lines = req
        .text
        .lines()
        .filter_map(|line| line.trim().strip_prefix("run workflow ")?.split_once(": "));
    for (name, input) in lines {
        let tool_call_id = format!("tool_{}", Uuid::new_v4().simple());
        let started = RuntimeEvent::ToolStarted {
            tool_call_id: tool_call_id.clone(),
            name: "run_workflow".to_string(),
            input: json!({ "name": name, "input": input }),
        };
        let _ = sink.send(started).await;
        let outcome = team_tools::start_workflow_in_turn(
            start,
            team_tools::WorkflowCall {
                space_id: &req.space_id,
                caller: &req.agent_id,
                thread_id: &req.thread_id,
                name,
                input: &json!(input),
            },
        );
        let finished = RuntimeEvent::ToolFinished {
            tool_call_id,
            is_error: outcome.is_error,
            output: outcome.output.to_string(),
            images: Vec::new(),
        };
        let _ = sink.send(finished).await;
    }
}

async fn emit_scripted_usage(sink: &mpsc::Sender<RuntimeEvent>, req: &TurnRequest) {
    let usage = Usage {
        input_tokens: 42,
        output_tokens: 24,
        cost_nanousd: Some(0),
        ..Usage::default()
    };
    TurnOutput::new(req, "scripted", "scripted", sink)
        .usage("scripted-v1", &usage)
        .await;
}

pub fn scripted_reply_text(user_text: &str) -> String {
    scripted_reply_chunks(user_text).concat()
}

fn scripted_reply_chunks(user_text: &str) -> Vec<String> {
    let trimmed = user_text.trim();
    if is_delegation_prompt(trimmed) || !is_consequential_request(trimmed) {
        return vec![
            "Acknowledged: ".to_string(),
            trimmed.to_string(),
            ". Scripted reply complete.".to_string(),
        ];
    }
    if wants_immediate_dispatch(trimmed) {
        return vec![
            "Dispatching now: ".to_string(),
            trimmed.to_string(),
            ". Scripted reply complete.".to_string(),
        ];
    }
    vec![
        "Before I start, I need one detail: what outcome should this produce? ".to_string(),
        "Reply with the outcome, or say just do it to dispatch immediately.".to_string(),
    ]
}

/// A task given to a teammate, or the result that comes back, of one task or of a workflow.
fn is_delegation_prompt(text: &str) -> bool {
    text.contains("This is an independent delegated conversation.")
        || text.starts_with("A teammate finished a task you delegated.")
        || text.starts_with("A workflow you started has ended.")
}

fn wants_immediate_dispatch(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("just do it")
        || lower.contains("yes, confirm")
        || lower.contains("go ahead and dispatch")
}

fn is_consequential_request(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    ["build ", "launch ", "implement ", "ship ", "create a team"]
        .iter()
        .any(|needle| lower.contains(needle))
}
