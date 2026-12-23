use std::path::PathBuf;

use anyhow::Context as _;
use async_trait::async_trait;
use sandcrab_agent::engine::{SandboxSpawner, TurnOutcome};
use tokio::sync::{mpsc, watch};
use tracing::warn;

use super::client::AcpTurn;
use super::guest::run_sandbox_turn;
use super::host::run_host_turn;
use super::launch::{agent_harness, guest_argv, vendor_model};
use super::prepare::install_harness;
use crate::runtime::crab::session::{SANDBOX_STOP_LIMIT, map_turn_outcome};
use crate::runtime::crab::{
    CrabRuntime, CrabRuntimeServices, TurnEnvironment, cancelled, context, save_turn_files,
};
use crate::runtime::handoff::maybe_handoff_prompt;
use crate::runtime::limits::read_limits_after_turn;
use crate::runtime::turn_output::TurnOutput;
use crate::runtime::{Runtime, RuntimeEvent, TurnRequest};
use crate::spaces::schema::{atomic_write, normalize_harness};
use crate::types::{RunError, RunId, RunOutcome};
use crate::vendor::add_harness;
use crate::vendor::{GUEST_TOOLS, tools_root};

/// The error of a turn whose harness needs the network, in a space that has it off.
pub const NETWORK_OFF: &str = "network_off";
const MCP_SCRIPT: &str = "polvo_mcp.py";

#[derive(Clone)]
pub struct AcpRuntime {
    /// Prepares the turn and starts its sandbox.
    crab: CrabRuntime,
}

impl AcpRuntime {
    pub fn new(crab: CrabRuntime) -> Self {
        Self { crab }
    }
}

#[derive(Clone)]
pub struct RoutedRuntime {
    live: CrabRuntime,
    acp: AcpRuntime,
}

impl RoutedRuntime {
    pub fn new(live: CrabRuntime) -> Self {
        let acp = AcpRuntime::new(live.clone());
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

    async fn cancel(&self, run_id: &RunId) {
        // Both runtimes wait for the same signal.
        self.live.cancel(run_id).await;
    }
}

#[async_trait]
impl Runtime for AcpRuntime {
    async fn run_turn(&self, req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>) {
        let run_id = req.run_id.clone();
        let _ = sink.send(RuntimeEvent::RunStarted).await;
        let mut cancel = self.crab.cancels.signal(&run_id);
        let (mut space_root, mut working_copy) = (None, None);
        let mut sandbox_stopped = true;
        let end = match self.crab.prepare_turn(&req).await {
            Ok(mut prepared) => {
                space_root = prepared.space_root.clone();
                working_copy = prepared.working_copy.take();
                let stopped = &mut sandbox_stopped;
                match self
                    .execute_turn(&req, &mut prepared, &mut cancel, &sink, stopped)
                    .await
                {
                    Ok(outcome) => map_turn_outcome(outcome, None),
                    Err(error) => (RunOutcome::Failed, Some(error)),
                }
            }
            Err(error) => (RunOutcome::Failed, Some(error)),
        };
        if let Some(svc) = self.crab.services()
            && let Some(bridge) = &svc.tools_bridge
        {
            bridge.revoke_run(&run_id).await;
        }
        let (outcome, error) = self.crab.cancels.end_run(&run_id, &cancel, end);
        save_turn_files(
            self.crab.services(),
            &req,
            space_root,
            working_copy,
            outcome == RunOutcome::Succeeded,
            sandbox_stopped,
        )
        .await;
        let _ = sink
            .send(RuntimeEvent::RunFinished { outcome, error })
            .await;
    }

    async fn cancel(&self, run_id: &RunId) {
        self.crab.cancel(run_id).await;
    }
}

impl AcpRuntime {
    async fn execute_turn(
        &self,
        req: &TurnRequest,
        prepared: &mut context::PreparedSpaceTurn,
        cancel: &mut watch::Receiver<bool>,
        sink: &mpsc::Sender<RuntimeEvent>,
        sandbox_stopped: &mut bool,
    ) -> Result<TurnOutcome, RunError> {
        if !prepared.env.sandbox.network {
            return Err(RunError {
                code: NETWORK_OFF.to_string(),
                message: "The network of this space is off, and Claude Code and Antigravity need it to reach their models. Turn it on in the space settings, or choose a Crab model.".to_string(),
            });
        }
        self.run_harness(req, prepared, cancel, sink, sandbox_stopped)
            .await
            .map_err(|err| RunError {
                code: "acp_unavailable".to_string(),
                message: format!("{err:#}"),
            })
    }

    async fn run_harness(
        &self,
        req: &TurnRequest,
        prepared: &mut context::PreparedSpaceTurn,
        cancel: &mut watch::Receiver<bool>,
        sink: &mpsc::Sender<RuntimeEvent>,
        sandbox_stopped: &mut bool,
    ) -> anyhow::Result<TurnOutcome> {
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
        let model = vendor_model(&harness, &prepared.chosen_model);
        let tools = attach_run_tools(self.crab.services(), req, prepared).await;
        let mut system_prompt = prepared.system_prompt.clone();
        if tools.is_some() {
            system_prompt.push_str(
                "\n\nPolvo workspace tools are available through the MCP server named polvo. Use those tools for wiki search, specialist creation and plan dispatch. Native vendor delegation is not a Polvo plan.",
            );
        }
        let mcp_servers = tools.unwrap_or_else(|| serde_json::json!([]));
        let text_with_history = maybe_handoff_prompt(
            self.crab.services().map(|s| &s.storage),
            &req.space_id,
            &req.thread_id,
            None,
            &req.text,
        );
        let host_argv = host_override_argv();
        let cwd = match &prepared.space_root {
            Some(root) if host_argv.is_some() => root.to_string_lossy().to_string(),
            _ => prepared.env.sandbox.default_cwd.clone(),
        };
        let turn = AcpTurn {
            cwd: &cwd,
            system_prompt: &system_prompt,
            text: &req.text,
            text_with_history: &text_with_history,
            resume_session: req.native_session_id.as_deref(),
            model: &model,
            mcp_servers: &mcp_servers,
        };
        let account_alias = prepared.chosen_alias.as_deref().unwrap_or(&harness);
        let mut output = TurnOutput::new(req, &harness, account_alias, sink);
        let outcome = match host_argv {
            Some(argv) => run_host_turn(&argv, &turn, cancel, &mut output).await,
            None => {
                let env = &mut prepared.env;
                self.run_in_sandbox(&harness, env, &turn, cancel, &mut output, sandbox_stopped)
                    .await
            }
        };
        if let Some(svc) = self.crab.services() {
            read_limits_after_turn(svc, &req.space_id, &harness, account_alias);
        }
        outcome
    }

    async fn run_in_sandbox(
        &self,
        harness: &str,
        env: &mut TurnEnvironment,
        turn: &AcpTurn<'_>,
        cancel: &mut watch::Receiver<bool>,
        output: &mut TurnOutput<'_>,
        sandbox_stopped: &mut bool,
    ) -> anyhow::Result<TurnOutcome> {
        let argv = guest_argv(harness).ok_or_else(|| {
            anyhow::anyhow!("no ACP launch command is configured for harness {harness}")
        })?;
        let spawner = tokio::select! {
            biased;
            () = cancelled(cancel) => return Ok(TurnOutcome::Interrupted),
            spawner = self.prepare_sandbox(harness, env) => spawner?,
        };
        let sandbox = spawner
            .spawn()
            .await
            .map_err(|err| anyhow::anyhow!("the sandbox of {harness} did not start: {err}"))?;
        let variables = &env.sandbox.variables;
        let outcome = run_sandbox_turn(&sandbox, &argv, variables, turn, cancel, output).await;
        *sandbox_stopped = match tokio::time::timeout(SANDBOX_STOP_LIMIT, sandbox.destroy()).await {
            Ok(Ok(_)) => true,
            stopped => {
                let error = stopped.map(|result| result.err());
                warn!(harness, ?error, "the sandbox may still be running");
                false
            }
        };
        outcome
    }

    /// A cancelled run stops waiting for this.
    async fn prepare_sandbox(
        &self,
        harness: &str,
        env: &mut TurnEnvironment,
    ) -> anyhow::Result<impl SandboxSpawner + use<>> {
        let services = self.crab.services();
        let data_dir = &services.context("live services are required")?.data_dir;
        // An install always runs to its end, so that two never write to the same folder.
        let (dir, name) = (data_dir.clone(), harness.to_string());
        tokio::spawn(async move { install_harness(&dir, &name).await }).await??;
        add_harness(data_dir, harness, &mut env.sandbox)?;
        self.crab.sandbox_spawner(env).await
    }
}

/// Lets the harness reach Polvo's tools until the run ends. Returns its list of MCP servers.
pub async fn attach_run_tools(
    services: Option<&CrabRuntimeServices>,
    req: &TurnRequest,
    prepared: &mut context::PreparedSpaceTurn,
) -> Option<serde_json::Value> {
    let svc = services?;
    let bridge = svc.tools_bridge.as_ref()?;
    let space_root = prepared.space_root.clone()?;
    let host_dir = tools_root(&svc.data_dir);
    // Another sandbox may be reading it.
    atomic_write(&host_dir.join(MCP_SCRIPT), include_bytes!("polvo_mcp.py")).ok()?;
    let dir = if host_override_argv().is_none() {
        PathBuf::from(GUEST_TOOLS)
    } else {
        host_dir
    };
    prepared.env.sandbox.tools_port = Some(bridge.port());
    let handle = bridge.mint(req, space_root).await;
    Some(serde_json::json!([{
        "name": "polvo",
        "command": "python3",
        "args": [dir.join(MCP_SCRIPT)],
        "env": [
            { "name": "POLVO_TOOLS_URL", "value": format!("http://127.0.0.1:{}", bridge.port()) },
            { "name": "POLVO_TOOLS_HANDLE", "value": handle }
        ]
    }]))
}

fn host_override_argv() -> Option<Vec<String>> {
    let raw = std::env::var("POLVO_ACP_COMMAND").ok()?;
    let argv: Vec<String> = raw.split_whitespace().map(ToOwned::to_owned).collect();
    if argv.is_empty() { None } else { Some(argv) }
}
