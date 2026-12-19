use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::{Mutex, mpsc};
use uuid::Uuid;

use crate::types::{RunError, RunOutcome, UsageRecord};

pub mod live;
pub mod providers;
pub mod team_tools;
pub mod tools;
pub use live::{LiveRuntime, LiveRuntimeConfig};

#[derive(Debug, Clone)]
pub struct TurnRequest {
    pub space_id: String,
    pub agent_id: String,
    pub thread_id: String,
    pub run_id: String,
    pub text: String,
    pub native_session_id: Option<String>,
    pub project_dir: String,
    pub readonly_dir: String,
}

#[derive(Debug, Clone)]
pub enum RuntimeEvent {
    RunStarted,
    MessageCreated {
        message_id: String,
        role: String,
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
        summary: String,
    },
    ToolFinished {
        tool_call_id: String,
        is_error: bool,
        summary: String,
    },
    RunUsage {
        input_tokens: u64,
        output_tokens: u64,
    },
    UsageRecorded(UsageRecord),
    NativeSessionUpdated {
        native_session_id: String,
    },
    RunFinished {
        outcome: RunOutcome,
        error: Option<RunError>,
    },
}

#[async_trait]
pub trait Runtime: Send + Sync {
    async fn run_turn(&self, req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>);
    async fn cancel(&self, run_id: &str);
}

#[derive(Clone)]
pub struct ScriptedRuntime {
    delay: Duration,
    cancelled: Arc<Mutex<HashSet<String>>>,
}

impl ScriptedRuntime {
    pub fn new(delay_ms: u64) -> Self {
        Self {
            delay: Duration::from_millis(delay_ms),
            cancelled: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    async fn is_cancelled(&self, run_id: &str) -> bool {
        self.cancelled.lock().await.contains(run_id)
    }

    async fn clear_cancelled(&self, run_id: &str) {
        self.cancelled.lock().await.remove(run_id);
    }

    async fn sleep_or_cancel(&self, run_id: &str) -> bool {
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
}

#[async_trait]
impl Runtime for ScriptedRuntime {
    async fn run_turn(&self, req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>) {
        let run_id = req.run_id.clone();
        let _ = sink.send(RuntimeEvent::RunStarted).await;

        let assistant_msg_id = format!("msg_{}", Uuid::new_v4().simple());
        let tool_call_id = format!("tool_{}", Uuid::new_v4().simple());

        if self.sleep_or_cancel(&run_id).await {
            self.clear_cancelled(&run_id).await;
            let _ = sink
                .send(RuntimeEvent::RunFinished {
                    outcome: RunOutcome::Cancelled,
                    error: None,
                })
                .await;
            return;
        }

        let _ = sink
            .send(RuntimeEvent::ToolStarted {
                tool_call_id: tool_call_id.clone(),
                name: "inspect_workspace".to_string(),
                summary: "Scanning workspace metadata (scripted)".to_string(),
            })
            .await;

        if self.sleep_or_cancel(&run_id).await {
            let _ = sink
                .send(RuntimeEvent::ToolFinished {
                    tool_call_id,
                    is_error: false,
                    summary: "Cancelled during scripted tool call".to_string(),
                })
                .await;
            self.clear_cancelled(&run_id).await;
            let _ = sink
                .send(RuntimeEvent::RunFinished {
                    outcome: RunOutcome::Cancelled,
                    error: None,
                })
                .await;
            return;
        }

        let _ = sink
            .send(RuntimeEvent::ToolFinished {
                tool_call_id,
                is_error: false,
                summary: "Workspace ready (scripted)".to_string(),
            })
            .await;

        let _ = sink
            .send(RuntimeEvent::MessageCreated {
                message_id: assistant_msg_id.clone(),
                role: "assistant".to_string(),
                text: String::new(),
            })
            .await;

        let chunks = [
            "Acknowledged: ".to_string(),
            req.text.trim().to_string(),
            ". Scripted reply complete.".to_string(),
        ];

        let mut full_text = String::new();
        for chunk in chunks {
            if self.sleep_or_cancel(&run_id).await {
                self.clear_cancelled(&run_id).await;
                let _ = sink
                    .send(RuntimeEvent::MessageCompleted {
                        message_id: assistant_msg_id,
                        text: full_text,
                    })
                    .await;
                let _ = sink
                    .send(RuntimeEvent::RunFinished {
                        outcome: RunOutcome::Cancelled,
                        error: None,
                    })
                    .await;
                return;
            }
            full_text.push_str(&chunk);
            let _ = sink
                .send(RuntimeEvent::MessageDelta {
                    message_id: assistant_msg_id.clone(),
                    text: chunk,
                })
                .await;
        }

        let _ = sink
            .send(RuntimeEvent::MessageCompleted {
                message_id: assistant_msg_id,
                text: full_text,
            })
            .await;

        let _ = sink
            .send(RuntimeEvent::RunUsage {
                input_tokens: 42,
                output_tokens: 24,
            })
            .await;
        let _ = sink
            .send(RuntimeEvent::UsageRecorded(UsageRecord {
                dedupe_key: format!("{}:resp:1", req.run_id),
                space_id: req.space_id.clone(),
                agent_id: req.agent_id.clone(),
                thread_id: req.thread_id.clone(),
                run_id: req.run_id.clone(),
                provider: "scripted".to_string(),
                account_alias: "scripted".to_string(),
                served_model: "scripted-v1".to_string(),
                input_tokens: 42,
                output_tokens: 24,
                cache_read_tokens: 0,
                cache_write_tokens: 0,
                cost_nanousd: Some(0),
                cost_provenance: "reported".to_string(),
                created_at: chrono::Utc::now()
                    .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            }))
            .await;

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

    async fn cancel(&self, run_id: &str) {
        self.cancelled.lock().await.insert(run_id.to_string());
    }
}
