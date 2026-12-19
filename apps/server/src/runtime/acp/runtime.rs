use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use sandcrab_sdk::{NetworkPolicy, Process, Sandcrab};
use tokio::sync::{Mutex, mpsc};
use uuid::Uuid;

use super::guest::{guest_spawner, run_guest_stdio_turn, spawn_guest_acp};
use super::host::run_host_command_turn;
use super::launch::{agent_harness, guest_argv};
use crate::runtime::live::{LiveRuntime, LiveRuntimeServices, context};
use crate::runtime::{Runtime, RuntimeEvent, TurnRequest};
use crate::types::{RunError, RunOutcome};

#[derive(Clone)]
pub struct AcpRuntime {
    sandcrab: Arc<Sandcrab>,
    template: String,
    model: String,
    network_policy: NetworkPolicy,
    services: Option<LiveRuntimeServices>,
    active: Arc<Mutex<HashMap<String, Arc<Process>>>>,
    pending_cancels: Arc<Mutex<HashSet<String>>>,
}

impl AcpRuntime {
    pub fn from_live(live: &LiveRuntime) -> Self {
        Self {
            sandcrab: live.sandcrab().clone(),
            template: live.template().to_string(),
            model: live.model().to_string(),
            network_policy: live.network_policy().clone(),
            services: live.services().cloned(),
            active: Arc::new(Mutex::new(HashMap::new())),
            pending_cancels: Arc::new(Mutex::new(HashSet::new())),
        }
    }
}

#[derive(Clone)]
pub struct RoutedRuntime {
    live: LiveRuntime,
    acp: AcpRuntime,
}

impl RoutedRuntime {
    pub fn new(live: LiveRuntime) -> Self {
        let acp = AcpRuntime::from_live(&live);
        Self { live, acp }
    }

    fn harness_for(&self, req: &TurnRequest) -> String {
        let Some(svc) = self.live.services() else {
            return "crab".to_string();
        };
        let Ok(Some(space)) = svc.storage.get_space(&req.space_id) else {
            return "crab".to_string();
        };
        if space.root_path.is_empty() {
            return "crab".to_string();
        }
        agent_harness(
            PathBuf::from(space.root_path).as_path(),
            &req.space_id,
            &req.agent_id,
        )
    }
}

#[async_trait]
impl Runtime for RoutedRuntime {
    async fn run_turn(&self, req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>) {
        if self.harness_for(&req) == "crab" {
            self.live.run_turn(req, sink).await;
        } else {
            self.acp.run_turn(req, sink).await;
        }
    }

    async fn cancel(&self, run_id: &str) {
        self.live.cancel(run_id).await;
        self.acp.cancel(run_id).await;
    }
}

#[async_trait]
impl Runtime for AcpRuntime {
    async fn run_turn(&self, req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>) {
        let run_id = req.run_id.clone();
        let _ = sink.send(RuntimeEvent::RunStarted).await;
        if self.pending_cancels.lock().await.remove(&run_id) {
            finish(&sink, RunOutcome::Cancelled, None).await;
            return;
        }
        if let Err(err) = self.execute_turn(&req, &sink).await {
            finish(
                &sink,
                RunOutcome::Failed,
                Some(RunError {
                    code: "acp_unavailable".to_string(),
                    message: err.to_string(),
                }),
            )
            .await;
        }
        self.active.lock().await.remove(&run_id);
        self.pending_cancels.lock().await.remove(&run_id);
    }

    async fn cancel(&self, run_id: &str) {
        if let Some(process) = self.active.lock().await.get(run_id).cloned() {
            let _ = process.cancel(None).await;
        } else {
            self.pending_cancels.lock().await.insert(run_id.to_string());
        }
    }
}

impl AcpRuntime {
    async fn execute_turn(
        &self,
        req: &TurnRequest,
        sink: &mpsc::Sender<RuntimeEvent>,
    ) -> anyhow::Result<()> {
        let prepared = context::prepare_space_turn(self.services.as_ref(), req, &self.model).await;
        let harness = prepared
            .space_root
            .as_ref()
            .map(|root| agent_harness(root, &req.space_id, &req.agent_id))
            .unwrap_or_else(|| "crab".to_string());
        let host_cwd = prepared
            .space_root
            .as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| ".".to_string());

        let result = if let Some(argv) = host_override_argv() {
            run_host_command_turn(
                &argv,
                &host_cwd,
                &prepared.system_prompt,
                &req.text,
                req.native_session_id.as_deref(),
            )
            .await?
            .1
        } else {
            self.run_guest_turn(req, &prepared, &harness).await?
        };

        emit_assistant(sink, &result.text).await;
        let _ = sink
            .send(RuntimeEvent::NativeSessionUpdated {
                native_session_id: result.session_id,
            })
            .await;
        let outcome = if result.stop_reason == "cancelled" {
            RunOutcome::Cancelled
        } else {
            RunOutcome::Succeeded
        };
        finish(sink, outcome, None).await;
        Ok(())
    }

    async fn run_guest_turn(
        &self,
        req: &TurnRequest,
        prepared: &context::PreparedSpaceTurn,
        harness: &str,
    ) -> anyhow::Result<super::client::AcpTurnResult> {
        let argv = guest_argv(harness).ok_or_else(|| {
            anyhow::anyhow!("no ACP launch command is configured for harness {harness}")
        })?;
        let spawner = guest_spawner(
            self.sandcrab.clone(),
            self.template.clone(),
            prepared.default_cwd.clone(),
            prepared.mounts.clone(),
            self.network_policy.clone(),
        );
        let (handle, mut stdin, stdout) =
            spawn_guest_acp(&spawner, &argv, &prepared.default_cwd)
                .await
                .map_err(|err| {
                    anyhow::anyhow!(
                        "{harness} ACP is not ready in the sandbox: {err}. Install the pinned guest adapter before selecting this harness."
                    )
                })?;
        self.active
            .lock()
            .await
            .insert(req.run_id.clone(), handle.process.clone());
        let result = run_guest_stdio_turn(
            &mut stdin,
            stdout,
            &prepared.default_cwd,
            &prepared.system_prompt,
            &req.text,
            req.native_session_id.as_deref(),
        )
        .await;
        let _ = handle.process.close_stdin().await;
        drop(handle.sandbox);
        result
    }
}

fn host_override_argv() -> Option<Vec<String>> {
    let raw = std::env::var("POLVO_ACP_COMMAND").ok()?;
    let argv: Vec<String> = raw.split_whitespace().map(ToOwned::to_owned).collect();
    if argv.is_empty() { None } else { Some(argv) }
}

async fn emit_assistant(sink: &mpsc::Sender<RuntimeEvent>, text: &str) {
    let message_id = format!("msg_{}", Uuid::new_v4().simple());
    let _ = sink
        .send(RuntimeEvent::MessageCreated {
            message_id: message_id.clone(),
            role: "assistant".to_string(),
            text: String::new(),
        })
        .await;
    if !text.is_empty() {
        let _ = sink
            .send(RuntimeEvent::MessageDelta {
                message_id: message_id.clone(),
                text: text.to_string(),
            })
            .await;
    }
    let _ = sink
        .send(RuntimeEvent::MessageCompleted {
            message_id,
            text: text.to_string(),
        })
        .await;
}

async fn finish(sink: &mpsc::Sender<RuntimeEvent>, outcome: RunOutcome, error: Option<RunError>) {
    let _ = sink
        .send(RuntimeEvent::RunFinished { outcome, error })
        .await;
}
