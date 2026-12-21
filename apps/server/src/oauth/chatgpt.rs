use std::path::Path;

use anyhow::{Context, Result};
use sandcrab_agent::llm::siwc::Issuer;
use tokio::task::AbortHandle;

/// Starts a sign-in and returns its page, the loopback address it redirects to and the
/// listener there.
pub async fn start(agent_dir: &Path) -> Result<(String, String, AbortHandle)> {
    std::fs::create_dir_all(agent_dir)?;
    let pending = sandcrab_agent::llm::siwc::start(&Issuer::openai(), agent_dir)
        .await
        .map_err(|e| anyhow::anyhow!(e.to_string()))
        .context("failed to start ChatGPT sign-in")?;
    let url = pending.url().to_string();
    let callback = pending.redirect_uri().to_string();
    let file = agent_dir.join(sandcrab_agent::llm::siwc::FILE_NAME);
    let listener = tokio::spawn(async move {
        let _ = pending.finish(&file, super::SIGN_IN_LIMIT).await;
    });
    Ok((url, callback, listener.abort_handle()))
}

/// Hands a callback address the browser could not open to the listener on this machine. That
/// happens when Polvo runs on a server: the provider redirects only to loopback, which is the
/// browser's own machine.
pub async fn forward_callback(callback: &str, pasted: &str) -> Result<()> {
    let pasted = pasted.trim();
    if !pasted.starts_with(&format!("{callback}?")) {
        anyhow::bail!(
            "paste the whole address of the page the browser ended on, starting with {callback}"
        );
    }
    let res = reqwest::get(pasted)
        .await
        .context("the sign-in is no longer waiting; start again")?;
    if !res.status().is_success() {
        anyhow::bail!(
            "the sign-in did not accept that address ({}); start again",
            res.status()
        );
    }
    Ok(())
}
