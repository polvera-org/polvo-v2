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
use uuid::Uuid;

use crate::storage::{SecretStore, Storage};

pub const OAUTH_PROVIDERS: &[&str] = &["chatgpt_siwc", "claude", "antigravity"];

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
    started_at: std::time::SystemTime,
    ready_at_start: bool,
    cli: Option<cli::CliLogin>,
    /// The loopback address a ChatGPT sign-in redirects to.
    callback: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OAuthSessionView {
    pub id: String,
    pub provider: String,
    pub url: Option<String>,
    pub status: String,
    pub needs_code: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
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
        let begun = self.begin(&req.provider).await?;
        let view = OAuthSessionView {
            id: id.clone(),
            provider: req.provider.clone(),
            url: Some(begun.url),
            status: "pending".to_string(),
            needs_code: begun.needs_code,
            error: None,
        };
        let started_at = std::time::SystemTime::now();
        let ready_at_start = login_ready(&req.provider, &begun.secret_path, started_at).await;
        let session = Arc::new(Mutex::new(OAuthSession {
            view: view.clone(),
            alias: req.alias.trim().to_string(),
            billing_space_id: req.billing_space_id,
            monthly_fee_cents: req.monthly_fee_cents,
            secret_path: begun.secret_path,
            started_at,
            ready_at_start,
            cli: begun.cli,
            callback: begun.callback,
        }));
        self.inner.sessions.lock().await.insert(id, session.clone());
        self.spawn_watch(session, storage, secrets);
        Ok(view)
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

    async fn begin(&self, provider: &str) -> Result<BegunLogin> {
        match provider {
            "chatgpt_siwc" => {
                let dir = self.inner.data_dir.join("oauth").join("chatgpt");
                let (url, callback) = chatgpt::start(&dir).await?;
                Ok(BegunLogin {
                    url,
                    // Only when the browser cannot reach this machine's loopback.
                    needs_code: true,
                    secret_path: dir.join(sandcrab_agent::llm::siwc::FILE_NAME),
                    cli: None,
                    callback: Some(callback),
                })
            }
            "claude" | "antigravity" => self.begin_guest_cli(provider).await,
            other => bail!("unsupported oauth provider '{other}'"),
        }
    }

    async fn begin_guest_cli(&self, provider: &str) -> Result<BegunLogin> {
        crate::vendor::ensure_guest_payloads(&self.inner.data_dir).await?;
        let secret_path = self.inner.data_dir.join("oauth").join(provider);
        std::fs::create_dir_all(&secret_path)?;
        let (bin, args) = guest::docker_login_argv(&self.inner.data_dir, provider)?;
        let login = cli::spawn_login_owned(&bin, &args, &[]).await?;
        let url = cli::wait_for_url(&login.output, Duration::from_secs(45)).await?;
        sandcrab_agent::llm::siwc::open_browser(&url);
        Ok(BegunLogin {
            url,
            needs_code: true,
            secret_path,
            cli: Some(login),
            callback: None,
        })
    }

    fn spawn_watch(
        &self,
        session: Arc<Mutex<OAuthSession>>,
        storage: Storage,
        secrets: SecretStore,
    ) {
        tokio::spawn(async move {
            if let Err(err) = watch_until_done(&session, &storage, &secrets).await {
                let mut guard = session.lock().await;
                if guard.view.status == "pending" {
                    guard.view.status = "failed".to_string();
                    guard.view.error = Some(err.to_string());
                }
            }
        });
    }
}

struct BegunLogin {
    url: String,
    needs_code: bool,
    secret_path: PathBuf,
    cli: Option<cli::CliLogin>,
    callback: Option<String>,
}

async fn watch_until_done(
    session: &Arc<Mutex<OAuthSession>>,
    storage: &Storage,
    secrets: &SecretStore,
) -> Result<()> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5 * 60);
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
