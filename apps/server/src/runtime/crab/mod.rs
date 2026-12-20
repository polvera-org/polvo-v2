mod cancel;
pub mod context;
pub mod environment;
pub(super) mod prompt;
pub(crate) mod sandbox;
pub(crate) mod session;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use sandcrab_agent::llm::LlmClient;
use sandcrab_agent::llm::openai_chat::{OpenAiChatClient, OpenAiChatConfig};
use sandcrab_agent::llm::provider::{SUBQ_BASE_URL, SUBQ_KEY_ENV, Secret, StaticKey};
use sandcrab_agent::ports::store::FileSessionStore;
use sandcrab_agent::{AgentBuilder, SessionOptions};
use sandcrab_sdk::{
    DockerConfig, HostMount, MountDelivery, MountPolicy, MountRoot, NetworkPolicy, ReapScope,
    ResourceOverrides, SandboxConfig, Sandcrab,
};
use tokio::sync::{mpsc, watch};

use crate::events::EventHub;
use crate::proposals::{TurnEnd, WorkingCopy, save_after_turn};
use crate::runtime::providers::build_provider_client;
use crate::runtime::turn_output::TurnOutput;
use crate::runtime::{Runtime, RuntimeEvent, TurnRequest};
use crate::storage::{SecretStore, Storage};
use crate::types::{ProviderAccountSecret, RunError, RunId, RunOutcome};
use crate::vendor::{SANDBOX_TEMPLATE, ensure_gh};
use crate::wiki::{WikiIndexManager, commit_wiki_changes};

pub(crate) use cancel::{Cancels, cancelled};
pub use environment::{MountEntry, TurnEnvironment, check_project_folder, is_reserved_variable};
pub use prompt::compose_space_system_prompt;
pub use sandbox::{
    SpaceSandboxSpawner, detect_crabd_path, detect_sandcrab_template_dirs, path_is_file,
};

pub const DEFAULT_MODEL: &str = "subq-savant-latest";
const MEMORY_MB: u64 = 4096;
const NO_CRABD: &str =
    "crabd binary not found; set SANDCRAB_CRABD or install ~/.sandcrab/dist/current/crabd";

#[derive(Clone)]
pub struct CrabRuntimeServices {
    pub storage: Storage,
    pub secrets: SecretStore,
    pub wiki_index: WikiIndexManager,
    pub hub: EventHub,
    pub workcopies_dir: PathBuf,
    pub data_dir: PathBuf,
    pub tools_bridge: Option<crate::runtime::ToolsBridge>,
}

impl CrabRuntimeServices {
    /// Opens what a server keeps in its data directory. The tools bridge listens on a
    /// port, so `main` starts it.
    pub fn open(data_dir: PathBuf) -> Result<Self> {
        let workcopies_dir = data_dir.join("workcopies");
        std::fs::create_dir_all(&workcopies_dir)?;
        Ok(Self {
            storage: Storage::open(&data_dir.join("polvo.sqlite3"))?,
            secrets: SecretStore::open_or_create(&data_dir)?,
            wiki_index: WikiIndexManager::new(data_dir.join("wiki-index")),
            hub: EventHub::new(),
            workcopies_dir,
            data_dir,
            tools_bridge: None,
        })
    }
}

#[derive(Debug, Clone)]
pub struct CrabRuntimeConfig {
    pub data_dir: PathBuf,
    pub model: String,
    pub crabd_path: Option<PathBuf>,
    pub templates_dir: Option<PathBuf>,
    pub template_pins_dir: Option<PathBuf>,
    pub api_key: String,
}

impl CrabRuntimeConfig {
    /// Build a live runtime configuration requiring `SUBQ_API_KEY` in the process environment.
    pub fn from_env(data_dir: PathBuf) -> Result<Self> {
        let api_key = std::env::var(SUBQ_KEY_ENV)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .with_context(|| {
                format!(
                    "{SUBQ_KEY_ENV} is required for --runtime live (no credential file fallback)"
                )
            })?;
        Ok(Self::build(data_dir, api_key))
    }

    /// Build a live runtime configuration allowing provider credentials from either env or encrypted DB.
    pub fn from_env_or_store(data_dir: PathBuf) -> Result<Self> {
        let api_key = std::env::var(SUBQ_KEY_ENV).unwrap_or_default();
        Ok(Self::build(data_dir, api_key))
    }

    fn build(data_dir: PathBuf, api_key: String) -> Self {
        let model = std::env::var("POLVO_MODEL")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_MODEL.to_string());
        let (templates_dir, template_pins_dir) = detect_sandcrab_template_dirs();

        Self {
            data_dir,
            model,
            crabd_path: detect_crabd_path(),
            templates_dir,
            template_pins_dir,
            api_key,
        }
    }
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

/// Both runtimes call this once for every prepared turn, after its sandbox has stopped and before
/// they report the end of the run.
pub(crate) async fn save_turn_files(
    svc: Option<&CrabRuntimeServices>,
    req: &TurnRequest,
    space_root: Option<PathBuf>,
    working_copy: Option<WorkingCopy>,
    succeeded: bool,
    sandbox_stopped: bool,
) {
    let (Some(svc), Some(space_root)) = (svc, space_root) else {
        return;
    };
    if let Some(copy) = working_copy {
        let end = if !sandbox_stopped {
            TurnEnd::SandboxStillRunning
        } else if succeeded {
            TurnEnd::Succeeded
        } else {
            TurnEnd::Unfinished
        };
        save_after_turn(svc.storage.clone(), &svc.hub, space_root.clone(), copy, end).await;
    }

    let index = svc.wiki_index.clone();
    let (space_id, agent_id) = (req.space_id.clone(), req.agent_id.clone());
    let committed = tokio::task::spawn_blocking(move || {
        commit_wiki_changes(&index, &space_id, &space_root, &agent_id)
    })
    .await;
    if let Err(err) = committed.map_err(Into::into).flatten() {
        tracing::warn!(run_id = %req.run_id, error = %err, "wiki changes were not committed and indexed");
    }
}

#[derive(Clone)]
pub struct CrabRuntime {
    fallback_llm: Option<Arc<dyn LlmClient>>,
    store: Arc<FileSessionStore>,
    config: CrabRuntimeConfig,
    services: Option<CrabRuntimeServices>,
    pub(crate) cancels: Cancels,
}

impl CrabRuntime {
    pub fn new(config: CrabRuntimeConfig) -> Result<Self> {
        let fallback_llm = if !config.api_key.trim().is_empty() {
            Some(build_subq_client(
                config.api_key.clone(),
                config.model.clone(),
            )?)
        } else {
            None
        };

        let sessions_dir = config.data_dir.join("sessions");
        std::fs::create_dir_all(&sessions_dir)
            .with_context(|| format!("failed to create sessions dir {}", sessions_dir.display()))?;
        let store = Arc::new(FileSessionStore::new(sessions_dir));

        if config.crabd_path.is_none() {
            tracing::warn!("{NO_CRABD}");
        }
        Ok(Self {
            fallback_llm,
            store,
            config,
            services: None,
            cancels: Cancels::default(),
        })
    }

    pub fn with_services(mut self, services: CrabRuntimeServices) -> Self {
        self.services = Some(services);
        self
    }

    pub fn model(&self) -> &str {
        &self.config.model
    }

    /// A Sandcrab whose sandboxes can see `folders` and nothing else of the host.
    fn sandcrab(&self, folders: Vec<MountRoot>) -> Result<Sandcrab> {
        let crabd_path = self.config.crabd_path.clone().context(NO_CRABD)?;
        let state_dir = self.config.data_dir.join("sandcrab");
        let run_dir = state_dir.join("run");
        std::fs::create_dir_all(&run_dir)
            .with_context(|| format!("failed to create sandcrab run dir {}", run_dir.display()))?;
        let mut builder = Sandcrab::builder()
            .state_dir(state_dir)
            .docker(DockerConfig {
                crabd_path,
                state_dir: run_dir,
                ..Default::default()
            })
            .mount_policy(
                MountPolicy::new(folders, Vec::new())
                    .context("failed to allow the folders of the sandbox")?,
            );
        if let Some(dir) = &self.config.templates_dir {
            builder = builder.templates_dir(dir);
        }
        if let Some(dir) = &self.config.template_pins_dir {
            builder = builder.template_pins_dir(dir);
        }
        builder.build().context("failed to build Sandcrab SDK")
    }

    /// Removes the sandboxes that an earlier process of this data directory left behind.
    pub async fn remove_leftover_sandboxes(&self) -> Result<()> {
        self.sandcrab(Vec::new())?
            .reap_orphans(ReapScope::Owned)
            .await?;
        Ok(())
    }

    /// Fails if the files of the space or of the agent are not valid.
    pub async fn prepare_turn(
        &self,
        req: &TurnRequest,
    ) -> Result<context::PreparedSpaceTurn, RunError> {
        let (data_dir, model) = (&self.config.data_dir, &self.config.model);
        context::prepare_space_turn(self.services.as_ref(), req, data_dir, model).await
    }

    /// Every harness starts its sandbox here.
    pub async fn sandbox_spawner(&self, env: &TurnEnvironment) -> Result<SpaceSandboxSpawner> {
        let mut config = SandboxConfig::from_template(SANDBOX_TEMPLATE)
            .ttl(None)
            .default_cwd(&env.default_cwd)
            .network(if env.network {
                NetworkPolicy::Unrestricted
            } else {
                NetworkPolicy::Disabled
            })
            .resources(ResourceOverrides {
                memory_mb: Some(MEMORY_MB),
                ..Default::default()
            })
            .tmp_exec(true);
        config.env = env.variables.clone();
        if let Some(port) = env.tools_port {
            config = config.forward(port);
        }
        let mut folders = Vec::with_capacity(env.mounts.len());
        for mount in &env.mounts {
            let path = std::fs::canonicalize(&mount.host_path)
                .with_context(|| format!("failed to open folder {}", mount.host_path.display()))?;
            if path != mount.host_path {
                bail!("a link replaced the folder {}", mount.host_path.display());
            }
            folders.push(MountRoot {
                path: path.clone(),
                max_mode: mount.mode,
            });
            config.host_mounts.push(HostMount {
                path,
                guest_path: Some(mount.guest_path.clone()),
                mode: mount.mode,
                delivery: MountDelivery::Live,
                sync: None,
            });
        }
        let sandcrab = self.sandcrab(folders)?;
        // The turn does not wait for the download. The sandbox sees gh as soon as it is there.
        let data_dir = self.config.data_dir.clone();
        tokio::spawn(async move {
            if let Err(err) = ensure_gh(&data_dir).await {
                tracing::warn!(error = %err, "gh is not installed; the next turn tries again");
            }
        });
        Ok(SpaceSandboxSpawner { sandcrab, config })
    }

    pub fn session_store(&self) -> &Arc<FileSessionStore> {
        &self.store
    }

    pub fn services(&self) -> Option<&CrabRuntimeServices> {
        self.services.as_ref()
    }

    async fn resolve_llm(
        &self,
        account_alias: Option<&str>,
        model: &str,
    ) -> Result<(Arc<dyn LlmClient>, String, String)> {
        if let Some(svc) = &self.services
            && let Some(ProviderAccountSecret {
                provider,
                alias,
                encrypted_secret,
            }) = svc.storage.get_provider_account_secret(account_alias)?
        {
            if crate::runtime::providers::is_harness_provider(&provider) {
                bail!(
                    "account '{alias}' is a coding-agent login; pick an API or ChatGPT account for Crab"
                );
            }
            let secret = svc.secrets.decrypt(&encrypted_secret)?;
            let client = build_provider_client(&provider, &secret, model)?;
            return Ok((client, provider, alias));
        }
        if let Some(llm) = &self.fallback_llm {
            return Ok((llm.clone(), "subq".to_string(), "env:subq".to_string()));
        }
        bail!(
            "No provider account configured; add one in Settings -> Credentials or set SUBQ_API_KEY"
        )
    }

    async fn build_turn_agent(
        &self,
        req: &TurnRequest,
        prepared: context::PreparedSpaceTurn,
    ) -> Result<(sandcrab_agent::Agent, session::TurnExecutionContext)> {
        let (llm, provider, account_alias) = self
            .resolve_llm(prepared.chosen_alias.as_deref(), &prepared.chosen_model)
            .await?;

        let spawner = Arc::new(self.sandbox_spawner(&prepared.env).await?);

        let mut builder = AgentBuilder::new(llm)
            .system(prepared.system_prompt)
            .sandbox(spawner)
            .session_store(self.store.clone());

        for tool in prepared.tools {
            builder = builder.caller_tool(tool);
        }

        let agent = builder
            .build()
            .map_err(|e| anyhow::anyhow!("failed to build Sandcrab agent: {e}"))?;

        let ctx = session::TurnExecutionContext {
            turn: req.clone(),
            provider,
            account_alias,
            served_model: prepared.chosen_model,
            space_root: prepared.space_root,
            services: self.services.clone(),
        };

        Ok((agent, ctx))
    }

    /// Run the turn until its sandbox has stopped.
    async fn execute_turn(
        &self,
        req: &TurnRequest,
        prepared: context::PreparedSpaceTurn,
        cancel: &mut watch::Receiver<bool>,
        sink: &mpsc::Sender<RuntimeEvent>,
    ) -> session::TurnResult {
        let (agent, ctx) = match self.build_turn_agent(req, prepared).await {
            Ok(v) => v,
            Err(err) => {
                return session::TurnResult::not_started("sandbox_unavailable", err);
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
                return session::TurnResult::not_started("session_open_failed", err);
            }
        };

        let session_id = handle.session().to_string();
        if req.native_session_id.as_deref() != Some(session_id.as_str()) {
            let _ = sink
                .send(RuntimeEvent::NativeSessionUpdated {
                    native_session_id: session_id,
                })
                .await;
        }

        let mut result = if *cancel.borrow() {
            session::TurnResult::new(RunOutcome::Cancelled, None)
        } else {
            let prompt = crate::runtime::handoff::maybe_handoff_prompt(
                self.services.as_ref().map(|s| &s.storage),
                &req.space_id,
                &req.thread_id,
                req.native_session_id.as_deref(),
                &req.text,
            );
            match handle.prompt(&prompt) {
                Ok(_) => {
                    let output = TurnOutput::new(req, &ctx.provider, &ctx.account_alias, sink);
                    let stop = async {
                        cancelled(cancel).await;
                        let _ = handle.cancel();
                        std::future::pending().await
                    };
                    tokio::select! {
                        result = session::drain_turn_events(&ctx, &handle, &mut events, output) => result,
                        result = stop => result,
                    }
                }
                Err(err) => session::TurnResult::failed(
                    "engine_stopped",
                    format!("failed to send prompt to session engine: {err}"),
                ),
            }
        };
        if !result.sandbox_stopped {
            let _ = handle.close();
            result.sandbox_stopped = session::wait_for_closed(&mut events).await;
        }
        result
    }
}

#[async_trait]
impl Runtime for CrabRuntime {
    async fn run_turn(&self, req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>) {
        let run_id = &req.run_id;
        let _ = sink.send(RuntimeEvent::RunStarted).await;

        let mut cancel = self.cancels.signal(run_id);
        let (mut space_root, mut working_copy) = (None, None);
        let result = match self.prepare_turn(&req).await {
            Ok(mut prepared) => {
                space_root = prepared.space_root.clone();
                working_copy = prepared.working_copy.take();
                self.execute_turn(&req, prepared, &mut cancel, &sink).await
            }
            Err(err) => session::TurnResult::not_started(&err.code, err.message),
        };
        let (outcome, error) =
            self.cancels
                .end_run(run_id, &cancel, (result.outcome, result.error));
        save_turn_files(
            self.services.as_ref(),
            &req,
            space_root,
            working_copy,
            outcome == RunOutcome::Succeeded,
            result.sandbox_stopped,
        )
        .await;
        let _ = sink
            .send(RuntimeEvent::RunFinished { outcome, error })
            .await;
    }

    async fn cancel(&self, run_id: &RunId) {
        self.cancels.cancel(run_id);
    }
}
