pub(crate) mod context;
pub(super) mod prompt;
pub(crate) mod sandbox;
mod session;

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

use crate::broker::{CredentialBroker, SecretStore};
use crate::events::EventHub;
use crate::runtime::providers::build_provider_client;
use crate::runtime::{Runtime, RuntimeEvent, TurnRequest};
use crate::storage::Storage;
use crate::types::{RunError, RunOutcome};
use crate::wiki::WikiIndexManager;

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

#[derive(Clone)]
pub struct CrabRuntime {
    fallback_llm: Option<Arc<dyn LlmClient>>,
    store: Arc<FileSessionStore>,
    sandcrab: Option<Arc<Sandcrab>>,
    template: String,
    model: String,
    network_policy: NetworkPolicy,
    services: Option<CrabRuntimeServices>,
    active_handles: Arc<Mutex<HashMap<String, EngineHandle>>>,
    pending_cancels: Arc<Mutex<HashSet<String>>>,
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

            let mut docker_cfg = DockerConfig::default();
            docker_cfg.crabd_path = crabd;
            docker_cfg.state_dir = docker_run_dir;
            docker_cfg.allow_unpinned_images = config.allow_unpinned_images;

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
            && let Some((provider, alias, enc)) =
                svc.storage.get_provider_account_secret(account_alias)?
        {
            if crate::runtime::providers::is_harness_provider(&provider) {
                bail!(
                    "account '{alias}' is a coding-agent login; pick an API or ChatGPT account for Crab"
                );
            }
            let secret = svc.secrets.decrypt(&enc)?;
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
    ) -> Result<(
        sandcrab_agent::Agent,
        session::TurnExecutionContext,
        Option<PathBuf>,
    )> {
        let prepared = context::prepare_space_turn(self.services.as_ref(), req, &self.model).await;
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
            network_policy: self.network_policy.clone(),
        });

        let mut builder = AgentBuilder::new(llm)
            .system(prepared.system_prompt)
            .sandbox(spawner)
            .session_store(self.store.clone());

        if prepared.attach_caller_tools {
            for def in context::polvo_caller_tool_defs() {
                builder = builder.caller_tool(def);
            }
        }
        if prepared.attach_team_tools {
            for def in context::polvo_team_tool_defs() {
                builder = builder.caller_tool(def);
            }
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
            hub: self.services.as_ref().map(|s| s.hub.clone()),
            working_copy: prepared.working_copy,
        };

        Ok((agent, ctx, prepared.git_helper_dir))
    }

    async fn cleanup_run_resources(&self, run_id: &str, git_helper_dir: Option<PathBuf>) {
        if let Some(svc) = &self.services
            && let Some(broker) = &svc.broker
        {
            broker.revoke_run(run_id).await;
        }
        if let Some(dir) = git_helper_dir {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

fn cleanup_working_copy(ctx: &session::TurnExecutionContext) {
    if let Some(copy) = &ctx.working_copy {
        let _ = std::fs::remove_dir_all(&copy.root);
    }
}

#[async_trait]
impl Runtime for CrabRuntime {
    async fn run_turn(&self, req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>) {
        let run_id = req.run_id.clone();
        let _ = sink.send(RuntimeEvent::RunStarted).await;

        let (agent, ctx, git_helper_dir) = match self.build_turn_agent(&req).await {
            Ok(v) => v,
            Err(err) => {
                self.cleanup_run_resources(&run_id, None).await;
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
                self.cleanup_run_resources(&run_id, git_helper_dir).await;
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
                    native_session_id: session_id,
                })
                .await;
        }

        if self.pending_cancels.lock().await.remove(&run_id) {
            let _ = handle.close();
            session::wait_for_closed(&mut events).await;
            session::reconcile_turn_working_copy(&ctx).await;
            self.cleanup_run_resources(&run_id, git_helper_dir).await;
            cleanup_working_copy(&ctx);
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

        let prompt = crate::runtime::handoff::maybe_handoff_prompt(
            self.services.as_ref().map(|s| &s.storage),
            &req.space_id,
            &req.thread_id,
            req.native_session_id.as_deref(),
            &req.text,
        );
        if let Err(err) = handle.prompt(&prompt) {
            self.active_handles.lock().await.remove(&run_id);
            let _ = handle.close();
            session::wait_for_closed(&mut events).await;
            session::reconcile_turn_working_copy(&ctx).await;
            self.cleanup_run_resources(&run_id, git_helper_dir).await;
            cleanup_working_copy(&ctx);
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

        session::drain_turn_events(&ctx, &handle, &mut events, &sink).await;

        self.active_handles.lock().await.remove(&run_id);
        self.pending_cancels.lock().await.remove(&run_id);
        self.cleanup_run_resources(&run_id, git_helper_dir).await;
        cleanup_working_copy(&ctx);
    }

    async fn cancel(&self, run_id: &str) {
        let maybe_handle = self.active_handles.lock().await.get(run_id).cloned();
        if let Some(handle) = maybe_handle {
            let _ = handle.cancel();
        } else {
            self.pending_cancels.lock().await.insert(run_id.to_string());
        }
        if let Some(svc) = &self.services
            && let Some(broker) = &svc.broker
        {
            broker.revoke_run(run_id).await;
        }
    }
}
