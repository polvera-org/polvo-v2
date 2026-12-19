use std::path::Path;

use anyhow::{Context, Result};
use sandcrab_agent::llm::siwc::{Issuer, SIGN_IN_TIMEOUT};

pub async fn start(agent_dir: &Path) -> Result<String> {
    std::fs::create_dir_all(agent_dir)?;
    let pending = sandcrab_agent::llm::siwc::start(&Issuer::openai(), agent_dir)
        .await
        .map_err(|e| anyhow::anyhow!(e.to_string()))
        .context("failed to start ChatGPT sign-in")?;
    let url = pending.url().to_string();
    sandcrab_agent::llm::siwc::open_browser(&url);
    let file = agent_dir.join(sandcrab_agent::llm::siwc::FILE_NAME);
    tokio::spawn(async move {
        let _ = pending.finish(&file, SIGN_IN_TIMEOUT).await;
    });
    Ok(url)
}
