//! The access token of the owner's Claude Code sign-in, for a turn that has its own Claude folder.

use std::path::Path;
use std::time::Duration;

use anyhow::{Result, bail};
use chrono::{DateTime, TimeDelta, Utc};
use tokio::sync::Mutex;
use tokio::time::{Instant, sleep, timeout};
use tracing::warn;

use crate::sandbox::{JobSandbox, SandboxEnvironment};
use crate::vendor::{GUEST_CLAUDE, add_harness};

/// Claude Code renews a token only when less than this is left, so Polvo does not ask earlier.
const RENEWED_WHEN_LEFT: TimeDelta = TimeDelta::minutes(5);
/// A renewal that is cut off can lose the sign-in, so this is far more than one takes.
const RENEWAL_LIMIT: Duration = Duration::from_secs(2 * 60);
/// How long another process of Claude Code may take to save the token that it is renewing.
const OTHER_RENEWAL_LIMIT: Duration = Duration::from_secs(30);
/// How long Polvo waits for a renewal before it leaves. launchd gives a program 20.
const LEAVING_LIMIT: Duration = Duration::from_secs(15);

/// Turns that start together wait here, and find the token that the first one renewed.
static RENEWING: Mutex<()> = Mutex::const_new(());

/// It has no `Debug`, so that no log shows it.
#[derive(Clone, PartialEq, Eq)]
pub struct ClaudeToken(String);

impl ClaudeToken {
    pub fn secret(&self) -> &str {
        &self.0
    }

    pub fn hide_in(&self, text: &str) -> String {
        text.replace(&self.0, "…")
    }

    /// The same for the last part of a longer text, which can start in the middle of the token.
    pub fn hide_in_end(&self, text: &str) -> String {
        let text = self.hide_in(text);
        let mut pieces = (1..self.0.len()).filter_map(|at| self.0.get(at..));
        match pieces.find_map(|piece| text.strip_prefix(piece)) {
            Some(rest) => format!("…{rest}"),
            None => text,
        }
    }
}

struct Login {
    token: ClaudeToken,
    ends_at: DateTime<Utc>,
}

impl Login {
    /// `None` while the file is not there or cannot be read. A sign-in that was refused has an
    /// empty token.
    fn read(data_dir: &Path) -> Option<Self> {
        let file = data_dir.join("oauth/claude/.credentials.json");
        let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
        let login = &saved["claudeAiOauth"];
        Some(Self {
            token: ClaudeToken(login["accessToken"].as_str()?.to_string()),
            ends_at: DateTime::from_timestamp_millis(login["expiresAt"].as_i64()?)?,
        })
    }

    fn lasts(&self, time: TimeDelta) -> bool {
        !self.token.0.is_empty() && self.ends_at > Utc::now() + time
    }
}

/// The token, renewed first when it is about to end. The caller may stop waiting: a renewal that
/// has begun still runs to its end.
pub async fn claude_token(data_dir: &Path) -> Result<ClaudeToken> {
    let data_dir = data_dir.to_path_buf();
    tokio::spawn(async move { current_or_renewed(&data_dir).await }).await?
}

async fn current_or_renewed(data_dir: &Path) -> Result<ClaudeToken> {
    let _renewing = RENEWING.lock().await;
    if let Some(login) = Login::read(data_dir)
        && login.lasts(RENEWED_WHEN_LEFT)
    {
        return Ok(login.token);
    }
    renew(data_dir).await?;
    let give_up = Instant::now() + OTHER_RENEWAL_LIMIT;
    loop {
        match Login::read(data_dir) {
            Some(login) if login.lasts(TimeDelta::zero()) => return Ok(login.token),
            Some(login) if login.token.0.is_empty() => break,
            _ if Instant::now() > give_up => break,
            _ => sleep(Duration::from_millis(500)).await,
        }
    }
    bail!(SIGN_IN_ENDED_TEXT)
}

/// Waits for a renewal that runs, and lets no other begin. Call it only before Polvo leaves.
pub async fn finish_renewal() {
    match timeout(LEAVING_LIMIT, RENEWING.lock()).await {
        Ok(renewing) => std::mem::forget(renewing),
        Err(_) => warn!("Polvo leaves while the sign-in of Claude Code is being renewed"),
    }
}

pub const SIGN_IN_ENDED_TEXT: &str = "The sign-in of Claude Code ended and could not be renewed. Try again in a minute. If that does not help, open Settings → Credentials and sign in to Claude Code again.";

/// Claude Code renews its own sign-in when it starts. This command starts it without a request to a
/// model. It ends well also when it renewed nothing, so only the file says what happened.
async fn renew(data_dir: &Path) -> Result<()> {
    let mut env = SandboxEnvironment::new(true);
    add_harness(data_dir, "claude", &mut env)?;
    let sandbox = JobSandbox::start(data_dir, env).await?;
    let command = sandbox.run(&[GUEST_CLAUDE, "plugin", "list"], |_| {});
    // Its own words are left out: they could hold a token.
    match timeout(RENEWAL_LIMIT, command).await {
        Ok(Ok(())) => {}
        Ok(Err(_)) => warn!("the command that renews the sign-in of Claude Code failed"),
        Err(_) => warn!("the command that renews the sign-in of Claude Code took too long"),
    }
    sandbox.stop().await;
    Ok(())
}
