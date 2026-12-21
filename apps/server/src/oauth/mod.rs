mod chatgpt;
mod cli;
mod guest;
mod parse;

use crate::types::SpaceId;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use tokio::task::AbortHandle;
use uuid::Uuid;

use crate::storage::{SecretStore, Storage};

pub const OAUTH_PROVIDERS: &[&str] = &["chatgpt_siwc", "claude", "antigravity"];

/// How long the install of Claude Code and Antigravity may take, on a slow network too.
const INSTALL_LIMIT: Duration = Duration::from_secs(10 * 60);
/// How long a login CLI may take to print its sign-in page.
const URL_LIMIT: Duration = Duration::from_secs(2 * 60);
/// How long the owner has to finish signing in on the provider's page.
pub(crate) const SIGN_IN_LIMIT: Duration = Duration::from_secs(15 * 60);

#[derive(Clone)]
pub struct OAuthHub {
    inner: Arc<OAuthInner>,
}

struct OAuthInner {
    data_dir: PathBuf,
    sessions: Mutex<HashMap<String, Arc<Mutex<OAuthSession>>>>,
}

struct OAuthSession {
    view: OAuthSessionView,
    alias: String,
    billing_space_id: Option<SpaceId>,
    monthly_fee_cents: i64,
    secret_path: PathBuf,
    /// Set when the sign-in page exists.
    started_at: std::time::SystemTime,
    ready_at_start: bool,
    cli: Option<cli::CliLogin>,
    /// The loopback address a ChatGPT sign-in redirects to.
    callback: Option<String>,
    /// The listener at `callback`.
    listener: Option<AbortHandle>,
    /// The task that runs the sign-in.
    task: Option<AbortHandle>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OAuthSessionView {
    pub id: String,
    pub provider: String,
    pub url: Option<String>,
    pub status: String,
    pub needs_code: bool,
    pub step: OAuthStep,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// What a sign-in is doing. The last step stays when it ends.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OAuthStep {
    /// Installing Claude Code and Antigravity, the first time only.
    Installing,
    /// Getting the provider's sign-in page.
    Starting,
    /// The page is in `url`; the owner signs in there.
    Waiting,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StartOAuthRequest {
    pub provider: String,
    pub alias: String,
    #[serde(default)]
    pub billing_space_id: Option<SpaceId>,
    #[serde(default)]
    pub monthly_fee_cents: i64,
}

impl OAuthHub {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            inner: Arc::new(OAuthInner {
                data_dir,
                sessions: Mutex::new(HashMap::new()),
            }),
        }
    }

    pub async fn start(
        &self,
        req: StartOAuthRequest,
        storage: Storage,
        secrets: SecretStore,
    ) -> Result<OAuthSessionView> {
        if !OAUTH_PROVIDERS.contains(&req.provider.as_str()) {
            bail!("unsupported oauth provider '{}'", req.provider);
        }
        if req.alias.trim().is_empty() {
            bail!("alias is required");
        }
        let id = format!("oauth_{}", &Uuid::new_v4().simple().to_string()[..12]);
        let installs =
            req.provider != "chatgpt_siwc" && !crate::vendor::payload_ready(&self.inner.data_dir);
        let view = OAuthSessionView {
            id: id.clone(),
            provider: req.provider.clone(),
            url: None,
            status: "pending".to_string(),
            needs_code: true,
            step: if installs {
                OAuthStep::Installing
            } else {
                OAuthStep::Starting
            },
            error: None,
        };
        let session = Arc::new(Mutex::new(OAuthSession {
            view: view.clone(),
            alias: req.alias.trim().to_string(),
            billing_space_id: req.billing_space_id,
            monthly_fee_cents: req.monthly_fee_cents,
            secret_path: self.secret_path(&req.provider),
            started_at: std::time::SystemTime::now(),
            ready_at_start: false,
            cli: None,
            callback: None,
            listener: None,
            task: None,
        }));
        self.inner.sessions.lock().await.insert(id, session.clone());
        let hub = self.clone();
        let running = session.clone();
        let task = tokio::spawn(async move {
            let session = running;
            if let Err(err) = hub.run(&session, &storage, &secrets).await {
                let mut guard = session.lock().await;
                // A sign-in that failed or hit its limit stops its login program and listener.
                guard.cli = None;
                if let Some(listener) = guard.listener.take() {
                    listener.abort();
                }
                if guard.view.status == "pending" {
                    guard.view.status = "failed".to_string();
                    let message = err.to_string();
                    guard.view.error = Some(if message.trim().is_empty() {
                        "Sign-in did not finish".to_string()
                    } else {
                        message
                    });
                }
            }
        });
        session.lock().await.task = Some(task.abort_handle());
        Ok(view)
    }

    /// Stops a pending sign-in. Its install, login program, container and listener go away.
    pub async fn cancel(&self, id: &str) -> Option<OAuthSessionView> {
        let session = self.inner.sessions.lock().await.get(id).cloned()?;
        let mut guard = session.lock().await;
        if guard.view.status == "pending" {
            for handle in [guard.task.take(), guard.listener.take()]
                .into_iter()
                .flatten()
            {
                handle.abort();
            }
            guard.cli = None;
            guard.view.status = "failed".to_string();
            guard.view.error = Some("Sign-in cancelled".to_string());
        }
        Some(guard.view.clone())
    }

    /// Gets the sign-in page, then waits for the owner to sign in.
    async fn run(
        &self,
        session: &Arc<Mutex<OAuthSession>>,
        storage: &Storage,
        secrets: &SecretStore,
    ) -> Result<()> {
        let provider = session.lock().await.view.provider.clone();
        let begun = self.begin(&provider, session).await?;
        let started_at = std::time::SystemTime::now();
        let ready_at_start = login_ready(&provider, &begun.secret_path, started_at).await;
        {
            let mut guard = session.lock().await;
            guard.view.url = Some(begun.url);
            guard.view.step = OAuthStep::Waiting;
            guard.started_at = started_at;
            guard.ready_at_start = ready_at_start;
            guard.cli = begun.cli;
            guard.callback = begun.callback;
            guard.listener = begun.listener;
        }
        watch_until_done(session, storage, secrets).await
    }

    fn secret_path(&self, provider: &str) -> PathBuf {
        let dir = self.inner.data_dir.join("oauth");
        match provider {
            "chatgpt_siwc" => dir
                .join("chatgpt")
                .join(sandcrab_agent::llm::siwc::FILE_NAME),
            other => dir.join(other),
        }
    }

    pub async fn status(&self, id: &str) -> Option<OAuthSessionView> {
        let session = self.inner.sessions.lock().await.get(id).cloned()?;
        Some(session.lock().await.view.clone())
    }

    pub async fn submit_code(&self, id: &str, code: &str) -> Result<OAuthSessionView> {
        let session = self
            .inner
            .sessions
            .lock()
            .await
            .get(id)
            .cloned()
            .context("oauth session not found")?;
        let mut guard = session.lock().await;
        if guard.view.status != "pending" {
            return Ok(guard.view.clone());
        }
        if let Some(callback) = guard.callback.clone() {
            let view = guard.view.clone();
            // The listener answers only after it saved the login, which the watch reads.
            drop(guard);
            chatgpt::forward_callback(&callback, code).await?;
            return Ok(view);
        }
        let cli = guard
            .cli
            .as_mut()
            .context("this sign-in does not take a pasted code")?;
        cli::write_code(&mut cli.stdin, code).await?;
        Ok(guard.view.clone())
    }

    async fn begin(
        &self,
        provider: &str,
        session: &Arc<Mutex<OAuthSession>>,
    ) -> Result<BegunLogin> {
        let secret_path = self.secret_path(provider);
        match provider {
            "chatgpt_siwc" => {
                let dir = secret_path.parent().context("no ChatGPT folder")?;
                let (url, callback, listener) = chatgpt::start(dir).await?;
                Ok(BegunLogin {
                    url,
                    secret_path,
                    cli: None,
                    callback: Some(callback),
                    listener: Some(listener),
                })
            }
            "claude" | "antigravity" => {
                let data_dir = &self.inner.data_dir;
                if !crate::vendor::payload_ready(data_dir) {
                    tokio::time::timeout(
                        INSTALL_LIMIT,
                        crate::vendor::ensure_guest_payloads(data_dir),
                    )
                    .await
                    .map_err(|_| {
                        anyhow::anyhow!(
                            "installing Claude Code and Antigravity took more than 10 minutes; check the network and start again"
                        )
                    })??;
                    session.lock().await.view.step = OAuthStep::Starting;
                }
                std::fs::create_dir_all(&secret_path)?;
                let container = crate::vendor::Container::new("login");
                let (bin, args) = guest::docker_login_argv(data_dir, provider, &container)?;
                let login = cli::spawn_login_owned(&bin, &args, container).await?;
                let url = cli::wait_for_url(&login.output, URL_LIMIT).await?;
                Ok(BegunLogin {
                    url,
                    secret_path,
                    cli: Some(login),
                    callback: None,
                    listener: None,
                })
            }
            other => bail!("unsupported oauth provider '{other}'"),
        }
    }
}

struct BegunLogin {
    url: String,
    secret_path: PathBuf,
    cli: Option<cli::CliLogin>,
    callback: Option<String>,
    listener: Option<AbortHandle>,
}

async fn watch_until_done(
    session: &Arc<Mutex<OAuthSession>>,
    storage: &Storage,
    secrets: &SecretStore,
) -> Result<()> {
    let deadline = tokio::time::Instant::now() + SIGN_IN_LIMIT;
    loop {
        if tokio::time::Instant::now() > deadline {
            bail!("sign-in timed out");
        }
        let (provider, secret_path, started_at, ready_at_start, has_cli) = {
            let guard = session.lock().await;
            (
                guard.view.provider.clone(),
                guard.secret_path.clone(),
                guard.started_at,
                guard.ready_at_start,
                guard.cli.is_some(),
            )
        };
        let ready = login_ready(&provider, &secret_path, started_at).await;
        if ready && !(has_cli && ready_at_start) {
            persist_account(session, storage, secrets).await?;
            return Ok(());
        }
        if let Some(code) = cli_exit_code(session).await {
            tokio::time::sleep(Duration::from_millis(400)).await;
            let ready = login_ready(&provider, &secret_path, started_at).await;
            if code == Some(0) || (ready && !ready_at_start) {
                persist_account(session, storage, secrets).await?;
                return Ok(());
            }
            bail!("{}", cli_failure(session).await);
        }
        tokio::time::sleep(Duration::from_millis(700)).await;
    }
}

async fn cli_exit_code(session: &Arc<Mutex<OAuthSession>>) -> Option<Option<i32>> {
    let mut guard = session.lock().await;
    guard.cli.as_mut()?.finished().map(|status| status.code())
}

async fn cli_failure(session: &Arc<Mutex<OAuthSession>>) -> String {
    let guard = session.lock().await;
    let Some(cli) = guard.cli.as_ref() else {
        return "Sign-in did not finish".to_string();
    };
    cli::login_failure_message(&cli.output_text().await)
}

async fn login_ready(
    provider: &str,
    secret_path: &Path,
    started_at: std::time::SystemTime,
) -> bool {
    match provider {
        "chatgpt_siwc" => sandcrab_agent::llm::siwc::signed_in(secret_path),
        "claude" => {
            if let Some(data_dir) = secret_path.parent().and_then(|p| p.parent())
                && cli::claude_guest_logged_in(data_dir).await
            {
                return true;
            }
            let Some(bin) = cli::find_bin("claude") else {
                return false;
            };
            cli::claude_logged_in(&bin, secret_path).await
        }
        "antigravity" => {
            cli::antigravity_guest_ready(secret_path)
                || cli::antigravity_logged_in(secret_path, started_at)
        }
        _ => false,
    }
}

async fn persist_account(
    session: &Arc<Mutex<OAuthSession>>,
    storage: &Storage,
    secrets: &SecretStore,
) -> Result<()> {
    let mut guard = session.lock().await;
    let encrypted = secrets.encrypt(&guard.secret_path.to_string_lossy())?;
    storage.upsert_provider_account(
        &guard.view.provider,
        &guard.alias,
        &encrypted,
        guard.billing_space_id.as_ref(),
        guard.monthly_fee_cents,
        "USD",
        None,
    )?;
    guard.view.status = "succeeded".to_string();
    guard.view.needs_code = false;
    Ok(())
}
