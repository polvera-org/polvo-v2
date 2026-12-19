use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use sandcrab_agent::engine::{
    EngineHandle, EventKind, SandboxSpawner, TurnOutcome,
};
use sandcrab_agent::llm::LlmClient;
use sandcrab_agent::llm::openai_chat::{OpenAiChatClient, OpenAiChatConfig};
use sandcrab_agent::llm::provider::{SUBQ_BASE_URL, SUBQ_KEY_ENV, Secret, StaticKey};
use sandcrab_agent::ports::store::FileSessionStore;
use sandcrab_agent::{AgentBuilder, SessionOptions};
use sandcrab_sdk::{
    DockerConfig, HostMount, MountDelivery, MountMode, MountPolicy, MountRoot, NetworkPolicy,
    Sandbox, SandboxConfig, Sandcrab,
};
use serde_json::Value;
use tokio::sync::{Mutex, mpsc};
use tracing::{info, warn};
use uuid::Uuid;

use crate::runtime::{Runtime, RuntimeEvent, TurnRequest};
use crate::types::{RunError, RunOutcome, UsageRecord};

pub const DEFAULT_MODEL: &str = "subq-savant-latest";
pub const DEFAULT_TEMPLATE: &str = "base";
const SYSTEM_PROMPT: &str = "You are Polvo, a helpful engineering assistant operating inside an isolated sandbox. \
Your writable workspace directory is /workspace/project. \
/workspace/fixture (when mounted) is read-only. \
Use the sandbox tools carefully and report exact results.";

#[derive(Debug, Clone)]
pub struct LiveRuntimeConfig {
    pub data_dir: PathBuf,
    pub model: String,
    pub template: String,
    pub crabd_path: Option<PathBuf>,
    pub templates_dir: Option<PathBuf>,
    pub template_pins_dir: Option<PathBuf>,
    pub api_key: String,
    pub allowed_mounts: Vec<MountRoot>,
    pub allow_unpinned_images: bool,
    pub network_policy: NetworkPolicy,
}

impl LiveRuntimeConfig {
    /// Build a live runtime configuration from explicit paths and process environment.
    ///
    /// Reads `SUBQ_API_KEY` (required), `POLVO_MODEL` (optional, defaults to
    /// `subq-savant-latest`), and `SANDCRAB_CRABD` (optional). Never reads `.env` files
    /// or Sandcrab credential files.
    pub fn from_env(data_dir: PathBuf, allowed_mounts: Vec<MountRoot>) -> Result<Self> {
        let api_key = std::env::var(SUBQ_KEY_ENV)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .with_context(|| {
                format!(
                    "{SUBQ_KEY_ENV} is required for --runtime live (no credential file fallback)"
                )
            })?;

        let model = std::env::var("POLVO_MODEL")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_MODEL.to_string());

        let (templates_dir, template_pins_dir) = detect_sandcrab_template_dirs();

        Ok(Self {
            data_dir,
            model,
            template: DEFAULT_TEMPLATE.to_string(),
            crabd_path: detect_crabd_path(),
            templates_dir,
            template_pins_dir,
            api_key,
            allowed_mounts,
            allow_unpinned_images: false,
            network_policy: NetworkPolicy::Disabled,
        })
    }
}

/// Detect the static `crabd` binary from `SANDCRAB_CRABD` or `~/.sandcrab/dist/current/crabd`.
pub fn detect_crabd_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("SANDCRAB_CRABD") {
        let path = PathBuf::from(p);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let candidate = PathBuf::from(home).join(".sandcrab/dist/current/crabd");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Detect default Sandcrab template and template-pin directories under `$SANDCRAB_HOME` or `~/.sandcrab`.
pub fn detect_sandcrab_template_dirs() -> (Option<PathBuf>, Option<PathBuf>) {
    let base = std::env::var_os("SANDCRAB_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".sandcrab")));

    let Some(home) = base else {
        return (None, None);
    };

    let templates = home.join("templates");
    let pins = home.join("template-pins");

    (
        templates.is_dir().then_some(templates),
        pins.is_dir().then_some(pins),
    )
}

/// Build the SubQ OpenAI-compatible chat client using an explicit API key.
pub fn build_subq_client(api_key: String, model: String) -> Result<Arc<dyn LlmClient>> {
    if api_key.trim().is_empty() {
        bail!("{SUBQ_KEY_ENV} must not be empty");
    }
    let mut cfg = OpenAiChatConfig::new(SUBQ_BASE_URL, model);
    cfg.provider = "subq".to_string();
    cfg.token = Some(Arc::new(StaticKey::new(
        Secret::new(api_key),
        format!("${SUBQ_KEY_ENV}"),
    )));
    let client = OpenAiChatClient::new(cfg).context("failed to initialize SubQ LLM client")?;
    Ok(Arc::new(client))
}

#[derive(Clone)]
pub struct LiveRuntime {
    llm: Arc<dyn LlmClient>,
    store: Arc<FileSessionStore>,
    sandcrab: Arc<Sandcrab>,
    template: String,
    model: String,
    network_policy: NetworkPolicy,
    active_handles: Arc<Mutex<HashMap<String, EngineHandle>>>,
    pending_cancels: Arc<Mutex<HashSet<String>>>,
}

impl LiveRuntime {
    pub fn new(config: LiveRuntimeConfig) -> Result<Self> {
        let llm = build_subq_client(config.api_key, config.model.clone())?;
        let sessions_dir = config.data_dir.join("sessions");
        std::fs::create_dir_all(&sessions_dir)
            .with_context(|| format!("failed to create sessions dir {}", sessions_dir.display()))?;
        let store = Arc::new(FileSessionStore::new(sessions_dir));

        let sandcrab_state = config.data_dir.join("sandcrab");
        let docker_run_dir = sandcrab_state.join("run");
        std::fs::create_dir_all(&docker_run_dir).with_context(|| {
            format!(
                "failed to create sandcrab run dir {}",
                docker_run_dir.display()
            )
        })?;

        let mut docker_cfg = DockerConfig::default();
        if let Some(crabd) = config.crabd_path {
            docker_cfg.crabd_path = crabd;
        } else {
            bail!(
                "crabd binary not found; set SANDCRAB_CRABD or install ~/.sandcrab/dist/current/crabd"
            );
        }
        docker_cfg.state_dir = docker_run_dir;
        docker_cfg.allow_unpinned_images = config.allow_unpinned_images;

        let mut canonical_roots = Vec::with_capacity(config.allowed_mounts.len());
        for root in config.allowed_mounts {
            let path = std::fs::canonicalize(&root.path).with_context(|| {
                format!("failed to canonicalize mount root {}", root.path.display())
            })?;
            canonical_roots.push(MountRoot {
                path,
                max_mode: root.max_mode,
            });
        }
        let policy = MountPolicy::new(canonical_roots, Vec::new())
            .context("failed to initialize Sandcrab mount policy")?;

        let mut builder = Sandcrab::builder()
            .state_dir(sandcrab_state)
            .docker(docker_cfg)
            .mount_policy(policy);

        if let Some(templates_dir) = config.templates_dir {
            builder = builder.templates_dir(templates_dir);
        }
        if let Some(pins_dir) = config.template_pins_dir {
            builder = builder.template_pins_dir(pins_dir);
        }

        let sandcrab = Arc::new(builder.build().context("failed to build Sandcrab SDK")?);

        Ok(Self {
            llm,
            store,
            sandcrab,
            template: config.template,
            model: config.model,
            network_policy: config.network_policy,
            active_handles: Arc::new(Mutex::new(HashMap::new())),
            pending_cancels: Arc::new(Mutex::new(HashSet::new())),
        })
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    pub fn template(&self) -> &str {
        &self.template
    }

    pub fn sandcrab(&self) -> &Arc<Sandcrab> {
        &self.sandcrab
    }

    pub fn session_store(&self) -> &Arc<FileSessionStore> {
        &self.store
    }

    fn build_space_agent(
        &self,
        project_dir: PathBuf,
        readonly_dir: PathBuf,
    ) -> Result<sandcrab_agent::Agent> {
        let spawner = Arc::new(SpaceSandboxSpawner {
            sandcrab: self.sandcrab.clone(),
            template: self.template.clone(),
            project_dir,
            readonly_dir,
            network_policy: self.network_policy.clone(),
        });

        AgentBuilder::new(self.llm.clone())
            .system(SYSTEM_PROMPT)
            .sandbox(spawner)
            .session_store(self.store.clone())
            .build()
            .map_err(|e| anyhow::anyhow!("failed to build Sandcrab agent: {e}"))
    }
}

struct SpaceSandboxSpawner {
    sandcrab: Arc<Sandcrab>,
    template: String,
    project_dir: PathBuf,
    readonly_dir: PathBuf,
    network_policy: NetworkPolicy,
}

#[async_trait]
impl SandboxSpawner for SpaceSandboxSpawner {
    async fn spawn(&self) -> Result<Sandbox, String> {
        let project_dir = std::fs::canonicalize(&self.project_dir).map_err(|e| {
            format!(
                "failed to canonicalize project_dir {}: {e}",
                self.project_dir.display()
            )
        })?;
        let readonly_dir = std::fs::canonicalize(&self.readonly_dir).map_err(|e| {
            format!(
                "failed to canonicalize readonly_dir {}: {e}",
                self.readonly_dir.display()
            )
        })?;

        let mut cfg = SandboxConfig::from_template(&self.template)
            .ttl(None)
            .default_cwd("/workspace/project")
            .network(self.network_policy.clone());

        cfg.host_mounts.push(HostMount {
            path: project_dir,
            guest_path: Some(PathBuf::from("/workspace/project")),
            mode: MountMode::ReadWrite,
            delivery: MountDelivery::Live,
            sync: None,
        });
        cfg.host_mounts.push(HostMount {
            path: readonly_dir,
            guest_path: Some(PathBuf::from("/workspace/fixture")),
            mode: MountMode::ReadOnly,
            delivery: MountDelivery::Live,
            sync: None,
        });

        self.sandcrab
            .spawn(cfg)
            .await
            .map_err(|e| format!("failed to spawn sandbox from template `{}`: {e}", self.template))
    }
}

#[async_trait]
impl Runtime for LiveRuntime {
    async fn run_turn(&self, req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>) {
        let run_id = req.run_id.clone();
        let _ = sink.send(RuntimeEvent::RunStarted).await;

        let agent = match self.build_space_agent(
            PathBuf::from(&req.project_dir),
            PathBuf::from(&req.readonly_dir),
        ) {
            Ok(agent) => agent,
            Err(err) => {
                let _ = sink
                    .send(RuntimeEvent::RunFinished {
                        outcome: RunOutcome::Failed,
                        error: Some(RunError {
                            code: "sandbox_unavailable".to_string(),
                            message: err.to_string(),
                        }),
                    })
                    .await;
                return;
            }
        };

        let scope = format!("polvo:{}:{}", req.space_id, req.agent_id);
        let open_result = match req.native_session_id.as_deref() {
            Some(id) if !id.trim().is_empty() => {
                agent
                    .resume(id, SessionOptions::new().scope(scope).authorize_resume(id))
                    .await
            }
            _ => agent.start(SessionOptions::new().scope(scope)).await,
        };

        let (handle, mut events) = match open_result {
            Ok(pair) => pair,
            Err(err) => {
                self.pending_cancels.lock().await.remove(&run_id);
                let _ = sink
                    .send(RuntimeEvent::RunFinished {
                        outcome: RunOutcome::Failed,
                        error: Some(RunError {
                            code: "session_open_failed".to_string(),
                            message: err.to_string(),
                        }),
                    })
                    .await;
                return;
            }
        };

        let session_id = handle.session().to_string();
        if req.native_session_id.as_deref() != Some(session_id.as_str()) {
            let _ = sink
                .send(RuntimeEvent::NativeSessionUpdated {
                    native_session_id: session_id.clone(),
                })
                .await;
        }

        // Check if cancel arrived before the session finished opening.
        let cancelled_early = self.pending_cancels.lock().await.remove(&run_id);
        if cancelled_early {
            let _ = handle.close();
            wait_for_closed(&mut events).await;
            let _ = sink
                .send(RuntimeEvent::RunFinished {
                    outcome: RunOutcome::Cancelled,
                    error: None,
                })
                .await;
            return;
        }

        self.active_handles
            .lock()
            .await
            .insert(run_id.clone(), handle.clone());

        if let Err(err) = handle.prompt(&req.text) {
            self.active_handles.lock().await.remove(&run_id);
            let _ = handle.close();
            wait_for_closed(&mut events).await;
            let _ = sink
                .send(RuntimeEvent::RunFinished {
                    outcome: RunOutcome::Failed,
                    error: Some(RunError {
                        code: "engine_stopped".to_string(),
                        message: format!("failed to send prompt to session engine: {err}"),
                    }),
                })
                .await;
            return;
        }

        let mut current_msg_id: Option<String> = None;
        let mut current_msg_text = String::new();
        let mut total_input_tokens: u64 = 0;
        let mut total_output_tokens: u64 = 0;
        let mut usage_seq: u64 = 0;
        let mut saw_usage = false;
        let mut emitted_terminal = false;
        let mut last_error: Option<String> = None;
        let mut sandbox_transport_lost: Option<String> = None;

        while let Some(event) = events.recv().await {
            match event.kind {
                EventKind::SandboxReady { info } => {
                    info!(
                        run_id = %run_id,
                        sandbox_id = %info.id,
                        backend = %info.backend,
                        template = %info.template,
                        spawn_ms = info.spawn.as_millis() as u64,
                        "sandbox ready"
                    );
                }
                EventKind::SandboxFailed { message } => {
                    warn!(run_id = %run_id, error = %message, "sandbox failed");
                    last_error = Some(message);
                }
                EventKind::TextDelta { text } => {
                    let msg_id = match current_msg_id.clone() {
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
                            current_msg_id = Some(id.clone());
                            id
                        }
                    };
                    current_msg_text.push_str(&text);
                    let _ = sink
                        .send(RuntimeEvent::MessageDelta {
                            message_id: msg_id,
                            text,
                        })
                        .await;
                }
                EventKind::BlockFinished { kind } if kind == "text" => {
                    if let Some(msg_id) = current_msg_id.take() {
                        let text = std::mem::take(&mut current_msg_text);
                        let _ = sink
                            .send(RuntimeEvent::MessageCompleted {
                                message_id: msg_id,
                                text,
                            })
                            .await;
                    }
                }
                EventKind::ToolCallStarted { id, name, input } => {
                    if let Some(msg_id) = current_msg_id.take() {
                        let text = std::mem::take(&mut current_msg_text);
                        let _ = sink
                            .send(RuntimeEvent::MessageCompleted {
                                message_id: msg_id,
                                text,
                            })
                            .await;
                    }
                    let summary = summarize_tool_input(&name, &input);
                    let _ = sink
                        .send(RuntimeEvent::ToolStarted {
                            tool_call_id: id,
                            name,
                            summary,
                        })
                        .await;
                }
                EventKind::ToolCallFinished { outcome, .. } => {
                    if outcome.is_error
                        && let Some(err_msg) = detect_sandbox_transport_loss(&outcome.output)
                    {
                        warn!(run_id = %run_id, error = %err_msg, "sandbox transport lost during tool call");
                        sandbox_transport_lost = Some(err_msg);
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
                    saw_usage = true;
                    usage_seq += 1;
                    total_input_tokens += usage.prompt_tokens();
                    total_output_tokens += usage.output_tokens;
                    let _ = sink
                        .send(RuntimeEvent::UsageRecorded(UsageRecord {
                            dedupe_key: format!("{run_id}:resp:{usage_seq}"),
                            space_id: req.space_id.clone(),
                            agent_id: req.agent_id.clone(),
                            thread_id: req.thread_id.clone(),
                            run_id: run_id.clone(),
                            provider: "subq".to_string(),
                            account_alias: "env:subq".to_string(),
                            served_model: self.model.clone(),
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
                            input_tokens: total_input_tokens,
                            output_tokens: total_output_tokens,
                        })
                        .await;
                }
                EventKind::Error { message } => {
                    warn!(run_id = %run_id, error = %message, "engine error");
                    last_error = Some(message);
                }
                EventKind::TurnFinished { outcome, usage, .. } => {
                    if let Some(msg_id) = current_msg_id.take() {
                        let text = std::mem::take(&mut current_msg_text);
                        let _ = sink
                            .send(RuntimeEvent::MessageCompleted {
                                message_id: msg_id,
                                text,
                            })
                            .await;
                    }

                    let final_input = usage.prompt_tokens().max(total_input_tokens);
                    let final_output = usage.output_tokens.max(total_output_tokens);
                    if !saw_usage && (final_input > 0 || final_output > 0) {
                        let _ = sink
                            .send(RuntimeEvent::RunUsage {
                                input_tokens: final_input,
                                output_tokens: final_output,
                            })
                            .await;
                    }

                    if !emitted_terminal {
                        emitted_terminal = true;
                        let effective_outcome = match (outcome, sandbox_transport_lost.take()) {
                            (TurnOutcome::Done, Some(msg)) => TurnOutcome::SandboxLost(msg),
                            (other, _) => other,
                        };
                        let (run_outcome, run_error) =
                            map_turn_outcome(effective_outcome, last_error.take());
                        let _ = sink
                            .send(RuntimeEvent::RunFinished {
                                outcome: run_outcome,
                                error: run_error,
                            })
                            .await;
                    }

                    // Close the session cleanly and wait for EventKind::Closed so no
                    // container leaks and no journal lock lingers.
                    let _ = handle.close();
                }
                EventKind::Closed {
                    sandbox,
                    destroy_error,
                } => {
                    if let Some(err) = destroy_error {
                        warn!(
                            run_id = %run_id,
                            sandbox = ?sandbox,
                            error = %err,
                            "sandbox destroy reported an error during close"
                        );
                    }
                    break;
                }
                _ => {}
            }
        }

        self.active_handles.lock().await.remove(&run_id);
        self.pending_cancels.lock().await.remove(&run_id);

        if let Some(msg_id) = current_msg_id.take() {
            let text = std::mem::take(&mut current_msg_text);
            let _ = sink
                .send(RuntimeEvent::MessageCompleted {
                    message_id: msg_id,
                    text,
                })
                .await;
        }

        if !emitted_terminal {
            let _ = sink
                .send(RuntimeEvent::RunFinished {
                    outcome: RunOutcome::Failed,
                    error: Some(RunError {
                        code: "runtime_stopped".to_string(),
                        message: last_error.unwrap_or_else(|| {
                            "Session event stream closed before emitting TurnFinished".to_string()
                        }),
                    }),
                })
                .await;
        }
    }

    async fn cancel(&self, run_id: &str) {
        let maybe_handle = self.active_handles.lock().await.get(run_id).cloned();
        if let Some(handle) = maybe_handle {
            let _ = handle.cancel();
        } else {
            self.pending_cancels.lock().await.insert(run_id.to_string());
        }
    }
}

async fn wait_for_closed(events: &mut sandcrab_agent::engine::Events) {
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

fn map_turn_outcome(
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
    if let Some(err) = output.get("error").and_then(|v| v.get("message")).and_then(Value::as_str) {
        return truncate_str(err, 200);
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

/// Check if a file path exists and is a regular file.
pub fn path_is_file(path: &Path) -> bool {
    path.is_file()
}
