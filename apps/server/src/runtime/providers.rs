use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use sandcrab_agent::llm::openai_chat::{OpenAiChatClient, OpenAiChatConfig};
use sandcrab_agent::llm::provider::{
    OPENCODE_GO_BASE_URL, OPENROUTER_BASE_URL, SUBQ_BASE_URL, Secret, StaticKey,
};
use sandcrab_agent::llm::siwc::{Issuer, SiwcAuth};
use sandcrab_agent::llm::{LlmClient, NoopSink, Request};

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

/// Sends the smallest request an API account allows, to show that its key and model work.
/// A coding-agent login has no such call: its vendor login is the check.
pub async fn check_provider(provider: &str, secret_or_path: &str, model: &str) -> Result<()> {
    if is_harness_provider(provider) {
        return Ok(());
    }
    if model.trim().is_empty() {
        bail!("name a model to check");
    }
    let client = build_provider_client(provider, secret_or_path, model)?;
    let messages = [serde_json::json!({
        "role": "user",
        "content": [{ "type": "text", "text": "Reply with OK." }],
    })];
    let request = Request {
        system: "",
        tools: &[],
        messages: &messages,
    };
    tokio::time::timeout(
        std::time::Duration::from_secs(60),
        client.send(&request).collect(&mut NoopSink),
    )
    .await
    .context("the provider did not answer within 60 s")??;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_coding_agent_login_needs_no_call() {
        check_provider("claude", "/no/such/login", "")
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_missing_chatgpt_login_fails_the_check() {
        let err = check_provider("chatgpt_siwc", "/no/such/token.json", "gpt-test")
            .await
            .unwrap_err();
        assert!(err.to_string().contains("sign in again"), "{err}");
    }

    #[tokio::test]
    async fn an_api_account_needs_a_model() {
        let err = check_provider("subq", "key", " ").await.unwrap_err();
        assert!(err.to_string().contains("model"), "{err}");
    }
}
