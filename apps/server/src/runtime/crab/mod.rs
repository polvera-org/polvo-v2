pub(crate) mod context;
pub(super) mod prompt;
pub(crate) mod sandbox;
pub(crate) mod session;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use sandcrab_agent::engine::EngineHandle;
use sandcrab_agent::llm::LlmClient;
use sandcrab_agent::llm::openai_chat::{OpenAiChatClient, OpenAiChatConfig};
use sandcrab_agent::llm::provider::{SUBQ_BASE_URL, SUBQ_KEY_ENV, Secret, StaticKey};
use sandcrab_agent::ports::store::FileSessionStore;
use sandcrab_agent::{AgentBuilder, SessionOptions};
use sandcrab_sdk::{DockerConfig, MountPolicy, MountRoot, NetworkPolicy, Sandcrab};
use tokio::sync::{Mutex, mpsc};

use crate::broker::CredentialBroker;
use crate::events::EventHub;
use crate::proposals::{TurnEnd, WorkingCopy, save_after_turn};
use crate::runtime::providers::build_provider_client;
use crate::runtime::{Runtime, RuntimeEvent, TurnRequest};
use crate::storage::{SecretStore, Storage};
use crate::types::{ProviderAccountSecret, RunId, RunOutcome};
use crate::wiki::{WikiIndexManager, commit_wiki_changes};

pub use prompt::compose_space_system_prompt;
pub use sandbox::{detect_crabd_path, detect_sandcrab_template_dirs, path_is_file};

pub const DEFAULT_MODEL: &str = "subq-savant-latest";
pub const DEFAULT_TEMPLATE: &str = "base";

#[derive(Clone)]
pub struct CrabRuntimeServices {
    pub storage: Storage,
    pub secrets: SecretStore,
    pub broker: Option<CredentialBroker>,
    pub wiki_index: WikiIndexManager,
    pub hub: EventHub,
    pub workcopies_dir: PathBuf,
    pub data_dir: PathBuf,
    pub tools_bridge: Option<crate::runtime::ToolsBridge>,
}

impl CrabRuntimeServices {
    /// Opens what a server keeps in its data directory. The broker and the tools bridge listen on
    /// a port, so `main` starts them.
    pub fn open(data_dir: PathBuf) -> Result<Self> {
        let workcopies_dir = data_dir.join("workcopies");
        std::fs::create_dir_all(&workcopies_dir)?;
        Ok(Self {
            storage: Storage::open(&data_dir.join("polvo.sqlite3"))?,
            secrets: SecretStore::open_or_create(&data_dir)?,
            broker: None,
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
    pub template: String,
    pub crabd_path: Option<PathBuf>,
    pub templates_dir: Option<PathBuf>,
    pub template_pins_dir: Option<PathBuf>,
    pub api_key: String,
    pub allowed_mounts: Vec<MountRoot>,
    pub allow_unpinned_images: bool,
    pub network_policy: NetworkPolicy,
}

impl CrabRuntimeConfig {
    /// Build a live runtime configuration requiring `SUBQ_API_KEY` in the process environment.
    pub fn from_env(data_dir: PathBuf, allowed_mounts: Vec<MountRoot>) -> Result<Self> {
        let api_key = std::env::var(SUBQ_KEY_ENV)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .with_context(|| {
                format!(
                    "{SUBQ_KEY_ENV} is required for --runtime live (no credential file fallback)"
                )
            })?;
        Ok(Self::build(data_dir, allowed_mounts, api_key))
    }

    /// Build a live runtime configuration allowing provider credentials from either env or encrypted DB.
    pub fn from_env_or_store(data_dir: PathBuf, allowed_mounts: Vec<MountRoot>) -> Result<Self> {
        let api_key = std::env::var(SUBQ_KEY_ENV).unwrap_or_default();
        Ok(Self::build(data_dir, allowed_mounts, api_key))
    }

    fn build(data_dir: PathBuf, allowed_mounts: Vec<MountRoot>, api_key: String) -> Self {
        let model = std::env::var("POLVO_MODEL")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_MODEL.to_string());
        let (templates_dir, template_pins_dir) = detect_sandcrab_template_dirs();

        Self {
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
    sandcrab: Option<Arc<Sandcrab>>,
    template: String,
    model: String,
    network_policy: NetworkPolicy,
    services: Option<CrabRuntimeServices>,
    active_handles: Arc<Mutex<HashMap<RunId, EngineHandle>>>,
    pending_cancels: Arc<Mutex<HashSet<RunId>>>,
}

impl CrabRuntime {
    pub fn new(config: CrabRuntimeConfig) -> Result<Self> {
        let fallback_llm = if !config.api_key.trim().is_empty() {
            Some(build_subq_client(config.api_key, config.model.clone())?)
        } else {
            None
        };

        let sessions_dir = config.data_dir.join("sessions");
        std::fs::create_dir_all(&sessions_dir)
            .with_context(|| format!("failed to create sessions dir {}", sessions_dir.display()))?;
        let store = Arc::new(FileSessionStore::new(sessions_dir));

        let sandcrab = if let Some(crabd) = config.crabd_path {
            let sandcrab_state = config.data_dir.join("sandcrab");
            let docker_run_dir = sandcrab_state.join("run");
            std::fs::create_dir_all(&docker_run_dir).with_context(|| {
                format!(
                    "failed to create sandcrab run dir {}",
                    docker_run_dir.display()
                )
            })?;

            let docker_cfg = DockerConfig {
                crabd_path: crabd,
                state_dir: docker_run_dir,
                allow_unpinned_images: config.allow_unpinned_images,
                ..Default::default()
            };

            let mut allowed = config.allowed_mounts;
            allowed.push(MountRoot {
                path: config.data_dir.clone(),
                max_mode: sandcrab_sdk::MountMode::ReadWrite,
            });
            let mut canonical_roots = Vec::with_capacity(allowed.len());
            for root in allowed {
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

            Some(Arc::new(
                builder.build().context("failed to build Sandcrab SDK")?,
            ))
        } else {
            tracing::warn!(
                "crabd binary not found; live turns need SANDCRAB_CRABD or ~/.sandcrab/dist/current/crabd"
            );
            None
        };
        Ok(Self {
            fallback_llm,
            store,
            sandcrab,
            template: config.template,
            model: config.model,
            network_policy: config.network_policy,
            services: None,
            active_handles: Arc::new(Mutex::new(HashMap::new())),
            pending_cancels: Arc::new(Mutex::new(HashSet::new())),
        })
    }

    pub fn with_services(mut self, services: CrabRuntimeServices) -> Self {
        self.services = Some(services);
        self
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    pub fn template(&self) -> &str {
        &self.template
    }

    pub fn sandcrab(&self) -> Option<&Arc<Sandcrab>> {
        self.sandcrab.as_ref()
    }

    pub fn session_store(&self) -> &Arc<FileSessionStore> {
        &self.store
    }

    pub fn network_policy(&self) -> &NetworkPolicy {
        &self.network_policy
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

        let sandcrab = self.sandcrab.clone().ok_or_else(|| {
            anyhow::anyhow!(
                "crabd binary not found; set SANDCRAB_CRABD or install ~/.sandcrab/dist/current/crabd"
            )
        })?;
        let spawner = Arc::new(sandbox::SpaceSandboxSpawner {
            sandcrab,
            template: self.template.clone(),
            default_cwd: prepared.default_cwd,
            mounts: prepared.mounts,
            network_policy: self.network_policy,
        });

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
            space_id: req.space_id.clone(),
            agent_id: req.agent_id.clone(),
            thread_id: req.thread_id.clone(),
            run_id: req.run_id.clone(),
            provider,
            account_alias,
            served_model: prepared.chosen_model,
            space_root: prepared.space_root,
            wiki_index: self.services.as_ref().map(|s| s.wiki_index.clone()),
            storage: self.services.as_ref().map(|s| s.storage.clone()),
            plans: req.plans.clone(),
        };

        Ok((agent, ctx))
    }

    /// Run the turn until its sandbox has stopped.
    async fn execute_turn(
        &self,
        req: &TurnRequest,
        prepared: context::PreparedSpaceTurn,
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

        let mut result = if self.pending_cancels.lock().await.remove(&req.run_id) {
            session::TurnResult::new(RunOutcome::Cancelled, None)
        } else {
            self.active_handles
                .lock()
                .await
                .insert(req.run_id.clone(), handle.clone());
            let prompt = crate::runtime::handoff::maybe_handoff_prompt(
                self.services.as_ref().map(|s| &s.storage),
                &req.space_id,
                &req.thread_id,
                req.native_session_id.as_deref(),
                &req.text,
            );
            match handle.prompt(&prompt) {
                Ok(_) => session::drain_turn_events(&ctx, &handle, &mut events, sink).await,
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

        let mut prepared =
            context::prepare_space_turn(self.services.as_ref(), &req, &self.model).await;
        let space_root = prepared.space_root.clone();
        let working_copy = prepared.working_copy.take();
        let git_helper_dir = prepared.git_helper_dir.take();
        let result = self.execute_turn(&req, prepared, &sink).await;

        self.active_handles.lock().await.remove(run_id);
        self.pending_cancels.lock().await.remove(run_id);
        if let Some(svc) = &self.services
            && let Some(broker) = &svc.broker
        {
            broker.revoke_run(run_id).await;
        }
        if let Some(dir) = git_helper_dir {
            let _ = std::fs::remove_dir_all(dir);
        }
        save_turn_files(
            self.services.as_ref(),
            &req,
            space_root,
            working_copy,
            result.outcome == RunOutcome::Succeeded,
            result.sandbox_stopped,
        )
        .await;
        let _ = sink
            .send(RuntimeEvent::RunFinished {
                outcome: result.outcome,
                error: result.error,
            })
            .await;
    }

    async fn cancel(&self, run_id: &RunId) {
        let maybe_handle = self.active_handles.lock().await.get(run_id).cloned();
        if let Some(handle) = maybe_handle {
            let _ = handle.cancel();
        } else {
            self.pending_cancels.lock().await.insert(run_id.clone());
        }
        if let Some(svc) = &self.services
            && let Some(broker) = &svc.broker
        {
            broker.revoke_run(run_id).await;
        }
    }
}
