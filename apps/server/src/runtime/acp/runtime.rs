use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, anyhow};
use async_trait::async_trait;
use sandcrab_agent::engine::{SandboxSpawner, TurnOutcome};
use sandcrab_sdk::Sandbox;
use tokio::sync::{mpsc, watch};
use tracing::warn;

use super::client::AcpTurn;
use super::guest::run_sandbox_turn;
use super::host::run_host_turn;
use super::launch::{agent_harness, guest_argv, vendor_model};
use super::prepare::{add_harness_of_turn, install_harness};
use super::sign_in::{AfterFailure, after_failure, second_failure};
use crate::config::acp_command;
use crate::oauth::ClaudeToken;
use crate::runtime::crab::session::{SANDBOX_STOP_LIMIT, map_turn_outcome};
use crate::runtime::crab::{
    CrabRuntime, CrabRuntimeServices, TurnEnvironment, cancelled, context, save_turn_files,
};
use crate::runtime::handoff::maybe_handoff_prompt;
use crate::runtime::limits::read_limits_after_turn;
use crate::runtime::prompt::append_vendor_tools;
use crate::runtime::steers::Steers;
use crate::runtime::turn_output::TurnOutput;
use crate::runtime::{Runtime, RuntimeEvent, Steered, TurnRequest};
use crate::spaces::schema::{atomic_write, normalize_harness};
use crate::types::{RunError, RunId, RunOutcome};
use crate::vendor::{GUEST_TOOLS, tools_root};

/// The error of a turn whose harness needs the network, in a space that has it off.
pub const NETWORK_OFF: &str = "network_off";
/// The error of a turn on Antigravity in a chat with a message from outside.
pub const ANTIGRAVITY_NOT_SUPPORTED: &str = "antigravity_not_supported";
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

    fn can_steer(&self, run_id: &RunId) -> bool {
        self.live.steers.is_open(run_id)
    }

    async fn steer(&self, run_id: &RunId, text: &str) -> Steered {
        // As the signal, one place for both. Each answers every text before it closes the stream of
        // the run: `turns` sends again, at the end of the turn, a text whose answer comes later.
        self.live.steers.steer(run_id, text).await
    }
}

#[async_trait]
impl Runtime for AcpRuntime {
    async fn run_turn(&self, req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>) {
        let run_id = req.run_id.clone();
        let _ = sink.send(RuntimeEvent::RunStarted).await;
        let mut cancel = self.crab.cancels.signal(&run_id);
        let (mut space_root, mut working_copy) = (None, None);
        let mut decisions = Vec::new();
        let mut sandbox_stopped = true;
        let end = match self.crab.prepare_turn(&req).await {
            Ok(mut prepared) => {
                space_root = prepared.space_root.clone();
                working_copy = prepared.working_copy.take();
                decisions = std::mem::take(&mut prepared.decisions);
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
        // The end of the run closes its signal, which stops an action that still runs. The
        // bridge then waits for it, so the run is not over while a sandbox of it is there.
        let (outcome, error) = self.crab.cancels.end_run(&run_id, &cancel, end);
        if let Some(svc) = self.crab.services()
            && let Some(bridge) = &svc.tools_bridge
        {
            bridge.revoke_run(&run_id).await;
        }
        save_turn_files(
            self.crab.services(),
            &req,
            space_root,
            working_copy,
            decisions,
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
    }

    async fn run_harness(
        &self,
        req: &TurnRequest,
        prepared: &mut context::PreparedSpaceTurn,
        cancel: &mut watch::Receiver<bool>,
        sink: &mpsc::Sender<RuntimeEvent>,
        sandbox_stopped: &mut bool,
    ) -> Result<TurnOutcome, RunError> {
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
        if harness == "antigravity" && prepared.env.outside_chat.is_some() {
            return Err(RunError {
                code: ANTIGRAVITY_NOT_SUPPORTED.to_string(),
                message: "This chat has messages from outside Polvo, or was started by a schedule or a finished task. Antigravity is not supported in such chats for now. Choose another model for the agent.".to_string(),
            });
        }
        let model = vendor_model(&harness, &prepared.chosen_model);
        let tools = attach_run_tools(self.crab.services(), req, prepared, cancel).await;
        let mut system_prompt = prepared.system_prompt.clone();
        if tools.is_some() {
            append_vendor_tools(&mut system_prompt);
        }
        let mcp_servers = tools.unwrap_or_else(|| serde_json::json!([]));
        let text = |session: Option<&str>| {
            maybe_handoff_prompt(
                self.crab.services().map(|s| &s.storage),
                &req.space_id,
                &req.thread_id,
                session,
                &req.text,
            )
        };
        let host_argv = acp_command();
        let cwd = match &prepared.space_root {
            Some(root) if host_argv.is_some() => root.to_string_lossy().to_string(),
            _ => prepared.env.sandbox.default_cwd.clone(),
        };
        let turn = AcpTurn {
            cwd: &cwd,
            system_prompt: &system_prompt,
            context: &prepared.context,
            text: &text,
            resume_session: req.native_session_id.as_deref(),
            must_resume: false,
            model: &model,
            mcp_servers: &mcp_servers,
            run_id: &req.run_id,
            steers: match harness.as_str() {
                "claude" => &self.crab.steers,
                // Antigravity does not know the method, so nobody can reach this turn.
                _ => &Steers::default(),
            },
            token: None,
        };
        let account_alias = prepared.chosen_alias.as_deref().unwrap_or(&harness);
        let mut output = TurnOutput::new(req, &harness, account_alias, sink);
        let outcome = match host_argv {
            Some(argv) => run_host_turn(&argv, &turn, cancel, &mut output)
                .await
                .map_err(|err| run_error("acp_unavailable", &err)),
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
    ) -> Result<TurnOutcome, RunError> {
        let argv = guest_argv(harness).ok_or_else(|| {
            let err = anyhow!("no ACP launch command is configured for harness {harness}");
            run_error("acp_unavailable", &err)
        })?;
        // As with Crab: whatever fails before there is a sandbox, the agent has got nothing.
        let not_started = |err| run_error("sandbox_unavailable", &err);
        let signal = cancel.clone();
        let services = self.crab.services().context("live services are required");
        let services = services.map_err(not_started)?;
        let (spawner, token) = tokio::select! {
            biased;
            () = cancelled(cancel) => return Ok(TurnOutcome::Interrupted),
            spawner = self.prepare_sandbox(services, harness, env, &signal) => spawner.map_err(not_started)?,
        };
        let sandbox = spawner
            .spawn()
            .await
            .map_err(|err| not_started(anyhow!("the sandbox of {harness} did not start: {err}")))?;
        let agent = AgentInSandbox {
            sandbox: &sandbox,
            argv: &argv,
            variables: &env.sandbox.variables,
        };
        let outcome = match token {
            None => (agent.run(turn, cancel, output).await)
                .map_err(|err| run_error("acp_unavailable", &err)),
            Some(token) => {
                let data_dir = &services.data_dir;
                (agent.run_with_token(data_dir, &token, turn, cancel, output)).await
            }
        };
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
        services: &CrabRuntimeServices,
        harness: &str,
        env: &mut TurnEnvironment,
        cancel: &watch::Receiver<bool>,
    ) -> anyhow::Result<(impl SandboxSpawner + use<>, Option<ClaudeToken>)> {
        let data_dir = &services.data_dir;
        // An install always runs to its end, so that two never write to the same folder.
        let (dir, name) = (data_dir.clone(), harness.to_string());
        tokio::spawn(async move { install_harness(&dir, &name).await }).await??;
        let token = add_harness_of_turn(data_dir, harness, env).await?;
        if harness == "claude" {
            let limit = u64::from(services.claude_command_limit_minutes) * 60_000;
            env.sandbox.set("BASH_MAX_TIMEOUT_MS", limit.to_string());
        }
        Ok((self.crab.sandbox_spawner(env, cancel).await?, token))
    }
}

/// The program of a harness in the sandbox of its turn.
struct AgentInSandbox<'a> {
    sandbox: &'a Sandbox,
    argv: &'a [String],
    variables: &'a BTreeMap<String, String>,
}

impl AgentInSandbox<'_> {
    async fn run(
        &self,
        turn: &AcpTurn<'_>,
        cancel: &mut watch::Receiver<bool>,
        output: &mut TurnOutput<'_>,
    ) -> anyhow::Result<TurnOutcome> {
        run_sandbox_turn(
            self.sandbox,
            self.argv,
            self.variables,
            turn,
            cancel,
            output,
        )
        .await
    }

    /// When the token ends in the middle of the turn, a new process goes on with a new one, once.
    async fn run_with_token(
        &self,
        data_dir: &Path,
        token: &ClaudeToken,
        turn: &AcpTurn<'_>,
        cancel: &mut watch::Receiver<bool>,
        output: &mut TurnOutput<'_>,
    ) -> Result<TurnOutcome, RunError> {
        let turn = AcpTurn {
            token: Some(token),
            ..*turn
        };
        let error = match self.run(&turn, cancel, output).await {
            Ok(outcome) => return Ok(outcome),
            Err(error) => error,
        };
        match after_failure(data_dir, error, token, cancel).await {
            AfterFailure::GoOn { session, token } => {
                let rest = turn.go_on(&session, &token);
                (self.run(&rest, cancel, output).await)
                    .map_err(|error| second_failure(error, &token))
            }
            AfterFailure::Stopped => Ok(TurnOutcome::Interrupted),
            AfterFailure::Failed(error) => Err(error),
        }
    }
}

fn run_error(code: &str, err: &anyhow::Error) -> RunError {
    RunError {
        code: code.to_string(),
        message: format!("{err:#}"),
    }
}

/// Lets the harness reach Polvo's tools until the run ends. Returns its list of MCP servers.
pub async fn attach_run_tools(
    services: Option<&CrabRuntimeServices>,
    req: &TurnRequest,
    prepared: &mut context::PreparedSpaceTurn,
    cancel: &watch::Receiver<bool>,
) -> Option<serde_json::Value> {
    let svc = services?;
    let bridge = svc.tools_bridge.as_ref()?;
    let space_root = prepared.space_root.clone()?;
    let host_dir = tools_root(&svc.data_dir);
    // Another sandbox may be reading it.
    atomic_write(&host_dir.join(MCP_SCRIPT), include_bytes!("polvo_mcp.py")).ok()?;
    let dir = if acp_command().is_none() {
        PathBuf::from(GUEST_TOOLS)
    } else {
        host_dir
    };
    prepared.env.sandbox.tools_port = Some(bridge.port());
    let handle = bridge.mint(req, space_root, cancel.clone()).await;
    Some(serde_json::json!([{
        "name": "polvo",
        "command": "/usr/bin/python3",
        "args": ["-I", dir.join(MCP_SCRIPT)],
        "env": [
            { "name": "POLVO_TOOLS_URL", "value": format!("http://127.0.0.1:{}", bridge.port()) },
            { "name": "POLVO_TOOLS_HANDLE", "value": handle }
        ]
    }]))
}
