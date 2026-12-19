use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use sandcrab_agent::llm::LlmClient;
use sandcrab_agent::llm::openai_chat::{OpenAiChatClient, OpenAiChatConfig};
use sandcrab_agent::llm::provider::{
    OPENCODE_GO_BASE_URL, OPENROUTER_BASE_URL, SUBQ_BASE_URL, Secret, StaticKey,
};
use sandcrab_agent::llm::siwc::{Issuer, SiwcAuth};

pub const ALLOWLISTED_API_PROVIDERS: &[&str] = &[
    "subq",
    "openrouter",
    "opencode_go",
    "openai",
    "anthropic",
    "chatgpt_siwc",
];

pub const ALLOWLISTED_STORED_PROVIDERS: &[&str] = &[
    "subq",
    "openrouter",
    "opencode_go",
    "openai",
    "anthropic",
    "chatgpt_siwc",
    "claude",
    "antigravity",
];

pub fn is_harness_provider(provider: &str) -> bool {
    matches!(provider, "claude" | "antigravity")
}

/// Build an explicit `LlmClient` for a specific bound provider account.
/// Never silently falls back to another provider or reads `.env` / `~/.sandcrab/credentials.json`.
pub fn build_provider_client(
    provider: &str,
    secret_or_path: &str,
    model: &str,
) -> Result<Arc<dyn LlmClient>> {
    let trimmed = secret_or_path.trim();
    if trimmed.is_empty() {
        bail!(
            "credential for provider '{provider}' is empty; reconnect in Settings -> Credentials"
        );
    }

    match provider {
        "subq" => {
            let mut cfg = OpenAiChatConfig::new(SUBQ_BASE_URL, model.to_string());
            cfg.provider = "subq".to_string();
            cfg.token = Some(Arc::new(StaticKey::new(
                Secret::new(trimmed.to_string()),
                "polvo:subq",
            )));
            Ok(Arc::new(
                OpenAiChatClient::new(cfg).context("failed to initialize SubQ client")?,
            ))
        }
        "openrouter" => {
            let mut cfg = OpenAiChatConfig::new(OPENROUTER_BASE_URL, model.to_string());
            cfg.provider = "openrouter".to_string();
            cfg.token = Some(Arc::new(StaticKey::new(
                Secret::new(trimmed.to_string()),
                "polvo:openrouter",
            )));
            Ok(Arc::new(
                OpenAiChatClient::new(cfg).context("failed to initialize OpenRouter client")?,
            ))
        }
        "opencode_go" => {
            let mut cfg = OpenAiChatConfig::new(OPENCODE_GO_BASE_URL, model.to_string());
            cfg.provider = "opencode-go".to_string();
            cfg.token = Some(Arc::new(StaticKey::new(
                Secret::new(trimmed.to_string()),
                "polvo:opencode_go",
            )));
            Ok(Arc::new(
                OpenAiChatClient::new(cfg).context("failed to initialize OpenCode Go client")?,
            ))
        }
        "openai" => {
            let mut cfg = OpenAiChatConfig::new("https://api.openai.com/v1", model.to_string());
            cfg.provider = "openai".to_string();
            cfg.token = Some(Arc::new(StaticKey::new(
                Secret::new(trimmed.to_string()),
                "polvo:openai",
            )));
            Ok(Arc::new(
                OpenAiChatClient::new(cfg).context("failed to initialize OpenAI client")?,
            ))
        }
        "chatgpt_siwc" => {
            // Explicit file path required: crab ignores SANDCRAB_STATE_DIR.
            let token_path = Path::new(trimmed);
            if !token_path.is_file() {
                bail!(
                    "ChatGPT siwc token file not found; sign in again in Settings -> Credentials"
                );
            }
            let auth = SiwcAuth::new(token_path, Issuer::openai())
                .context("failed to initialize ChatGPT siwc auth")?;
            let mut cfg = OpenAiChatConfig::new("https://api.openai.com/v1", model.to_string());
            cfg.provider = "chatgpt".to_string();
            cfg.token = Some(Arc::new(auth));
            Ok(Arc::new(
                OpenAiChatClient::new(cfg).context("failed to initialize ChatGPT siwc client")?,
            ))
        }
        other => bail!("unsupported provider '{other}'; allowed: {ALLOWLISTED_API_PROVIDERS:?}"),
    }
}
