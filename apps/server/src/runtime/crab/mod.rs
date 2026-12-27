mod cancel;
pub mod context;
pub mod environment;
pub mod session;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use sandcrab_agent::engine::{Budget, Limits};
use sandcrab_agent::llm::LlmClient;
use sandcrab_agent::llm::openai_chat::{OpenAiChatClient, OpenAiChatConfig};
use sandcrab_agent::llm::provider::{SUBQ_BASE_URL, SUBQ_KEY_ENV, Secret, StaticKey};
use sandcrab_agent::ports::store::FileSessionStore;
use sandcrab_agent::{AgentBuilder, SessionOptions};
use tokio::sync::{mpsc, watch};

use crate::arms::ConnectedArms;
use crate::config::{DEFAULT_CLAUDE_COMMAND_LIMIT_MINUTES, subq_api_key};
use crate::proposals::{TurnEnd, WorkingCopy, save_after_turn};
use crate::runtime::limits::{LimitReads, read_limits_after_turn};
use crate::runtime::providers::build_provider_client;
use crate::runtime::steers::Steers;
use crate::runtime::tools::ToolServices;
use crate::runtime::turn_output::TurnOutput;
use crate::runtime::{Runtime, RuntimeEvent, TurnRequest};
use crate::sandbox::{SandcrabInstall, SpaceSandboxSpawner};
use crate::spaces::git::checkpoint_space;
use crate::storage::{DATABASE_FILE, SecretStore, Storage};
use crate::types::{ProviderAccountSecret, RunError, RunId, RunOutcome, ThreadId};
use crate::vendor::ensure_gh;
use crate::wiki::WikiIndexManager;

pub(crate) use cancel::{Cancels, cancelled};
pub(crate) use environment::home_of;
pub use environment::{TurnEnvironment, check_project_folder, is_reserved_variable};

#[derive(Clone)]
pub struct CrabRuntimeServices {
    pub storage: Storage,
    pub secrets: SecretStore,
    pub wiki_index: WikiIndexManager,
    /// Who is connected is kept in memory: every user of it takes a clone of this one.
    pub arms: ConnectedArms,
    pub workcopies_dir: PathBuf,
    pub data_dir: PathBuf,
    pub tools_bridge: Option<crate::runtime::ToolsBridge>,
    pub limit_reads: LimitReads,
    pub claude_command_limit_minutes: u32,
}

impl CrabRuntimeServices {
    pub fn for_tools(&self) -> ToolServices<'_> {
        ToolServices {
            storage: &self.storage,
            wiki_index: &self.wiki_index,
            secrets: &self.secrets,
            data_dir: &self.data_dir,
            arms: &self.arms,
        }
    }

    /// Opens what a server keeps in its data directory. The tools bridge listens on a
    /// port, so `main` starts it.
    pub fn open(data_dir: PathBuf) -> Result<Self> {
        let workcopies_dir = data_dir.join("workcopies");
        std::fs::create_dir_all(&workcopies_dir)?;
        let storage = Storage::open(&data_dir.join(DATABASE_FILE))?;
        Ok(Self {
            arms: ConnectedArms::new(storage.clone()),
            storage,
            secrets: SecretStore::open_or_create(&data_dir)?,
            wiki_index: WikiIndexManager::new(data_dir.clone()),
            workcopies_dir,
            data_dir,
            tools_bridge: None,
            limit_reads: LimitReads::default(),
            claude_command_limit_minutes: DEFAULT_CLAUDE_COMMAND_LIMIT_MINUTES,
        })
    }
}

#[derive(Debug, Clone)]
pub struct CrabRuntimeConfig {
    pub data_dir: PathBuf,
    pub model: String,
    pub sandcrab: SandcrabInstall,
    pub api_key: String,
}

impl CrabRuntimeConfig {
    pub fn new(data_dir: PathBuf, model: String) -> Self {
        Self {
            data_dir,
            model,
            sandcrab: SandcrabInstall::detect(),
            api_key: subq_api_key().unwrap_or_default(),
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
    decisions: Vec<String>,
    succeeded: bool,
    sandbox_stopped: bool,
) {
    let (Some(svc), Some(space_root)) = (svc, space_root) else {
        return;
    };
    // A turn that did not succeed may not have reached the model: the next one tells them again.
    if succeeded && let Err(err) = svc.storage.mark_proposal_notices_delivered(&decisions) {
        tracing::warn!(run_id = %req.run_id, error = %err, "the agent will be told the owner's decisions again");
    }
    if let Some(copy) = working_copy {
        let end = if !sandbox_stopped {
            TurnEnd::SandboxStillRunning
        } else if succeeded {
            TurnEnd::Succeeded
        } else {
            TurnEnd::Unfinished
        };
        save_after_turn(svc.storage.clone(), space_root.clone(), copy, end).await;
    }

    let agent_id = req.agent_id.clone();
    let committed = tokio::task::spawn_blocking(move || {
        let commit = |what: &str, folders: &[&str]| {
            checkpoint_space(&space_root, agent_id.as_str(), what, Some(folders))
        };
        let tasks = commit("Update tasks and workflows", &["tasks", "workflows"]);
        commit("Update the wiki", &["wiki"]).and(tasks)
    })
    .await;
    if let Err(err) = committed.map_err(Into::into).flatten() {
        tracing::warn!(run_id = %req.run_id, error = %err, "changes of the wiki, the tasks or the workflows were not committed");
    }
}

#[derive(Clone)]
pub struct CrabRuntime {
    fallback_llm: Option<Arc<dyn LlmClient>>,
    store: Arc<FileSessionStore>,
    config: CrabRuntimeConfig,
    services: Option<CrabRuntimeServices>,
    pub(crate) cancels: Cancels,
    pub(crate) steers: Steers,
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

        if config.sandcrab.crabd_path.is_none() {
            tracing::warn!("crabd is not installed; agents cannot start their sandbox");
        }
        Ok(Self {
            fallback_llm,
            store,
            config,
            services: None,
            cancels: Cancels::default(),
            steers: Steers::default(),
        })
    }

    pub fn with_services(mut self, services: CrabRuntimeServices) -> Self {
        self.services = Some(services);
        self
    }

    pub fn model(&self) -> &str {
        &self.config.model
    }

    /// Removes the sandboxes that an earlier process of this data directory left behind.
    pub async fn remove_leftover_sandboxes(&self) -> Result<()> {
        let config = &self.config;
        config.sandcrab.remove_leftovers(&config.data_dir).await
    }

    /// Fails if the files of the space or of the agent are not valid.
    pub async fn prepare_turn(
        &self,
        req: &TurnRequest,
    ) -> Result<context::PreparedSpaceTurn, RunError> {
        let (data_dir, model) = (&self.config.data_dir, &self.config.model);
        context::prepare_space_turn(self.services.as_ref(), req, data_dir, model).await
    }

    /// Every harness starts its sandbox here. `cancel` is the signal of the turn.
    pub async fn sandbox_spawner(
        &self,
        env: &TurnEnvironment,
        cancel: &watch::Receiver<bool>,
    ) -> Result<SpaceSandboxSpawner> {
        let spawner = self
            .config
            .sandcrab
            .spawner(&self.config.data_dir, &env.sandbox)?
            .for_turn(cancel);
        // The turn does not wait for the download. The sandbox sees gh as soon as it is there.
        let data_dir = self.config.data_dir.clone();
        tokio::spawn(async move {
            if let Err(err) = ensure_gh(&data_dir).await {
                tracing::warn!(error = %err, "gh is not installed; the next turn tries again");
            }
        });
        Ok(spawner)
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
        thread: &ThreadId,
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
            let client = build_provider_client(&provider, &secret, model, thread)?;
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
        cancel: &watch::Receiver<bool>,
    ) -> Result<(
        sandcrab_agent::Agent,
        session::TurnExecutionContext,
        Arc<SpaceSandboxSpawner>,
    )> {
        let (llm, provider, account_alias) = self
            .resolve_llm(
                prepared.chosen_alias.as_deref(),
                &prepared.chosen_model,
                &req.thread_id,
            )
            .await?;

        let spawner = Arc::new(self.sandbox_spawner(&prepared.env, cancel).await?);

        let mut builder = AgentBuilder::new(llm)
            .system(prepared.system_prompt)
            .sandbox(spawner.clone())
            .session_store(self.store.clone())
            .max_turns(session::MAX_MODEL_STEPS)
            .limits(Limits {
                budget: Budget {
                    max_wall: Some(session::TURN_TIME_LIMIT),
                    ..Budget::default()
                },
                ..Limits::default()
            });

        for tool in prepared.tools {
            builder = builder.caller_tool(tool);
        }

        let agent = builder
            .build()
            .map_err(|e| anyhow::anyhow!("failed to build Sandcrab agent: {e}"))?;

        let ctx = session::TurnExecutionContext {
            turn: req.clone(),
            cancel: cancel.clone(),
            provider,
            account_alias,
            served_model: prepared.chosen_model,
            space_root: prepared.space_root,
            services: self.services.clone(),
        };

        Ok((agent, ctx, spawner))
    }

    /// Run the turn until its sandbox has stopped.
    async fn execute_turn(
        &self,
        req: &TurnRequest,
        prepared: context::PreparedSpaceTurn,
        cancel: &mut watch::Receiver<bool>,
        sink: &mpsc::Sender<RuntimeEvent>,
    ) -> session::TurnResult {
        let context = prepared.context.clone();
        let (agent, ctx, spawner) = match self.build_turn_agent(req, prepared, cancel).await {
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
            let prompt = format!("{context}\n\n{prompt}");
            match handle.prompt(prompt.trim_start()) {
                Ok(_) => {
                    let output = TurnOutput::new(req, &ctx.provider, &ctx.account_alias, sink);
                    let steers = self.steers.open(&req.run_id);
                    let stop = async {
                        cancelled(cancel).await;
                        let _ = handle.cancel();
                        std::future::pending().await
                    };
                    tokio::select! {
                        result = session::drain_turn_events(&ctx, &handle, &mut events, steers, output) => result,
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
            result.sandbox_stopped = session::wait_for_stop(&mut events, &spawner).await;
        }
        if let Some(svc) = &self.services {
            read_limits_after_turn(svc, &req.space_id, &ctx.provider, &ctx.account_alias);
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
        let mut decisions = Vec::new();
        let result = match self.prepare_turn(&req).await {
            Ok(mut prepared) => {
                space_root = prepared.space_root.clone();
                working_copy = prepared.working_copy.take();
                decisions = std::mem::take(&mut prepared.decisions);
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
            decisions,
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
