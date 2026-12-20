use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Context as _;
use async_trait::async_trait;
use sandcrab_sdk::{Process, Sandcrab};
use tokio::sync::{Mutex, mpsc};
use tracing::warn;
use uuid::Uuid;

use super::client::run_stdio_turn;
use super::guest::{guest_spawner, spawn_guest_acp};
use super::host::run_host_command_turn;
use super::launch::{agent_harness, guest_argv, vendor_model};
use crate::runtime::crab::session::SANDBOX_STOP_LIMIT;
use crate::runtime::crab::{CrabRuntime, CrabRuntimeServices, context, save_turn_files};
use crate::runtime::{Runtime, RuntimeEvent, TurnRequest};
use crate::spaces::schema::normalize_harness;
use crate::types::{RunError, RunOutcome};

#[derive(Clone)]
pub struct AcpRuntime {
    sandcrab: Option<Arc<Sandcrab>>,
    template: String,
    model: String,
    services: Option<CrabRuntimeServices>,
    active: Arc<Mutex<HashMap<String, Arc<Process>>>>,
    pending_cancels: Arc<Mutex<HashSet<String>>>,
}

impl AcpRuntime {
    pub fn from_crab(live: &CrabRuntime) -> Self {
        Self {
            sandcrab: live.sandcrab().cloned(),
            template: live.template().to_string(),
            model: live.model().to_string(),
            services: live.services().cloned(),
            active: Arc::new(Mutex::new(HashMap::new())),
            pending_cancels: Arc::new(Mutex::new(HashSet::new())),
        }
    }
}

#[derive(Clone)]
pub struct RoutedRuntime {
    live: CrabRuntime,
    acp: AcpRuntime,
}

impl RoutedRuntime {
    pub fn new(live: CrabRuntime) -> Self {
        let acp = AcpRuntime::from_crab(&live);
        Self { live, acp }
    }

    fn harness_for(&self, req: &TurnRequest) -> String {
        if let Some(harness) = req.harness_override.as_deref() {
            return normalize_harness(harness);
        }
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
        let mut prepared =
            context::prepare_space_turn(self.services.as_ref(), &req, &self.model).await;
        let space_root = prepared.space_root.clone();
        let working_copy = prepared.working_copy.take();
        let mut sandbox_stopped = true;
        let (outcome, error) = match self
            .execute_turn(&req, &prepared, &sink, &mut sandbox_stopped)
            .await
        {
            Ok(outcome) => (outcome, None),
            Err(err) => (
                RunOutcome::Failed,
                Some(RunError {
                    code: "acp_unavailable".to_string(),
                    message: err.to_string(),
                }),
            ),
        };
        if let Some(svc) = &self.services
            && let Some(bridge) = &svc.tools_bridge
        {
            bridge.revoke_run(&run_id).await;
        }
        self.active.lock().await.remove(&run_id);
        self.pending_cancels.lock().await.remove(&run_id);
        save_turn_files(
            self.services.as_ref(),
            &req,
            space_root,
            working_copy,
            outcome == RunOutcome::Succeeded,
            sandbox_stopped,
        )
        .await;
        finish(&sink, outcome, error).await;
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
        prepared: &context::PreparedSpaceTurn,
        sink: &mpsc::Sender<RuntimeEvent>,
        sandbox_stopped: &mut bool,
    ) -> anyhow::Result<RunOutcome> {
        let harness = prepared
            .space_root
            .as_ref()
            .map(|root| {
                req.harness_override
                    .as_deref()
                    .map(normalize_harness)
                    .unwrap_or_else(|| agent_harness(root, &req.space_id, &req.agent_id))
            })
            .unwrap_or_else(|| "crab".to_string());
        let host_cwd = prepared
            .space_root
            .as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| ".".to_string());

        let prompt = crate::runtime::handoff::maybe_handoff_prompt(
            self.services.as_ref().map(|s| &s.storage),
            &req.space_id,
            &req.thread_id,
            req.native_session_id.as_deref(),
            &req.text,
        );
        let model = vendor_model(&harness, &prepared.chosen_model);
        let tools = attach_run_tools(self.services.as_ref(), req, prepared).await;
        let mut system_prompt = prepared.system_prompt.clone();
        if tools.is_some() {
            system_prompt.push_str(
                "\n\nPolvo workspace tools are available through the MCP server named polvo. Use those tools for wiki search, specialist creation and plan dispatch. Native vendor delegation is not a Polvo plan.",
            );
        }
        let mcp_servers = tools
            .as_ref()
            .map(|grant| grant.mcp_servers.clone())
            .unwrap_or_else(|| serde_json::json!([]));
        let result = if let Some(argv) = host_override_argv() {
            run_host_command_turn(
                &argv,
                &host_cwd,
                &system_prompt,
                &prompt,
                req.native_session_id.as_deref(),
                Some(model.as_str()),
                &mcp_servers,
            )
            .await?
            .1
        } else {
            self.run_guest_turn(
                req,
                prepared,
                &harness,
                &prompt,
                &model,
                &system_prompt,
                &mcp_servers,
                tools.as_ref(),
                sandbox_stopped,
            )
            .await?
        };
        emit_assistant(sink, &result.text).await;
        let _ = sink
            .send(RuntimeEvent::NativeSessionUpdated {
                native_session_id: result.session_id,
            })
            .await;
        Ok(if result.stop_reason == "cancelled" {
            RunOutcome::Cancelled
        } else {
            RunOutcome::Succeeded
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_guest_turn(
        &self,
        req: &TurnRequest,
        prepared: &context::PreparedSpaceTurn,
        harness: &str,
        prompt: &str,
        model: &str,
        system_prompt: &str,
        mcp_servers: &serde_json::Value,
        tools: Option<&RunTools>,
        sandbox_stopped: &mut bool,
    ) -> anyhow::Result<super::client::AcpTurnResult> {
        let argv = guest_argv(harness).ok_or_else(|| {
            anyhow::anyhow!("no ACP launch command is configured for harness {harness}")
        })?;
        let data_dir = self
            .services
            .as_ref()
            .map(|s| s.data_dir.clone())
            .ok_or_else(|| anyhow::anyhow!("live services are required for guest ACP"))?;
        let mut mounts = prepared.mounts.clone();
        let network = super::prepare::prepare_guest_launch(&data_dir, harness, &mut mounts).await?;
        let mut env = super::prepare::guest_env(harness);
        if let Some(tools) = tools {
            mounts.push(crate::runtime::crab::sandbox::MountEntry {
                host_path: tools.script_dir.clone(),
                guest_path: PathBuf::from("/opt/polvo-tools"),
                mode: sandcrab_sdk::MountMode::ReadOnly,
            });
            env.push(("POLVO_TOOLS_URL".into(), tools.guest_url.clone()));
            env.push(("POLVO_TOOLS_HANDLE".into(), tools.handle.clone()));
        }
        let sandcrab = self.sandcrab.clone().ok_or_else(|| {
            anyhow::anyhow!(
                "crabd binary not found; set SANDCRAB_CRABD or install ~/.sandcrab/dist/current/crabd"
            )
        })?;
        let spawner = guest_spawner(
            sandcrab,
            self.template.clone(),
            prepared.default_cwd.clone(),
            mounts,
            network,
        );
        let (handle, mut stdin, stdout) =
            spawn_guest_acp(&spawner, &argv, &prepared.default_cwd, &env)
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
        let result = run_stdio_turn(
            &mut stdin,
            stdout,
            &prepared.default_cwd,
            system_prompt,
            prompt,
            req.native_session_id.as_deref(),
            Some(model),
            mcp_servers,
        )
        .await
        .context("guest ACP turn failed");
        let _ = handle.process.close_stdin().await;
        *sandbox_stopped =
            match tokio::time::timeout(SANDBOX_STOP_LIMIT, handle.sandbox.destroy()).await {
                Ok(Ok(_)) => true,
                stopped => {
                    let error = stopped.map(|result| result.err());
                    warn!(run_id = %req.run_id, ?error, "the sandbox may still be running");
                    false
                }
            };
        result
    }
}

struct RunTools {
    handle: String,
    guest_url: String,
    script_dir: PathBuf,
    mcp_servers: serde_json::Value,
}

async fn attach_run_tools(
    services: Option<&CrabRuntimeServices>,
    req: &TurnRequest,
    prepared: &context::PreparedSpaceTurn,
) -> Option<RunTools> {
    let svc = services?;
    let bridge = svc.tools_bridge.as_ref()?;
    let space_root = prepared.space_root.clone()?;
    let script_dir = svc.data_dir.join("tools");
    std::fs::create_dir_all(&script_dir).ok()?;
    let script_path = script_dir.join("polvo_mcp.py");
    std::fs::write(&script_path, include_str!("polvo_mcp.py")).ok()?;
    let handle = bridge
        .mint(
            &req.space_id,
            &req.agent_id,
            &req.thread_id,
            &req.run_id,
            space_root,
        )
        .await;
    let guest = host_override_argv().is_none();
    let url = if guest {
        bridge.guest_base_url()
    } else {
        bridge.host_base_url()
    };
    let command_script = if guest {
        "/opt/polvo-tools/polvo_mcp.py".to_string()
    } else {
        script_path.to_string_lossy().to_string()
    };
    Some(RunTools {
        handle: handle.clone(),
        guest_url: url.clone(),
        script_dir,
        mcp_servers: serde_json::json!([{
            "name": "polvo",
            "command": "python3",
            "args": [command_script],
            "env": [
                { "name": "POLVO_TOOLS_URL", "value": url },
                { "name": "POLVO_TOOLS_HANDLE", "value": handle }
            ]
        }]),
    })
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
