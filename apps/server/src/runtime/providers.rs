use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use sandcrab_agent::llm::openai_chat::{OpenAiChatClient, OpenAiChatConfig};
use sandcrab_agent::llm::provider::{
    OPENAI_BASE_URL, OPENCODE_GO_BASE_URL, OPENCODE_SESSION_HEADER, OPENROUTER_BASE_URL,
    SUBQ_BASE_URL, Secret, StaticKey, TokenSource,
};
use sandcrab_agent::llm::siwc::{Issuer, SiwcAuth};
use sandcrab_agent::llm::{LlmClient, NoopSink, Request, anthropic, opencode_go};
use serde::Serialize;
use serde_json::Value;

use crate::types::ThreadId;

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

/// A model that a provider lists for a key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListedModel {
    pub id: String,
    pub name: String,
}

/// Asks the provider which models this account can use (`GET .../models`).
pub async fn list_provider_models(
    provider: &str,
    secret_or_path: &str,
) -> Result<Vec<ListedModel>> {
    let secret = secret_or_path.trim();
    let bearer = |token: &str| vec![("authorization".to_string(), format!("Bearer {token}"))];
    let (url, headers) = match provider {
        "subq" => (format!("{SUBQ_BASE_URL}/models"), bearer(secret)),
        "openrouter" => (format!("{OPENROUTER_BASE_URL}/models"), bearer(secret)),
        "opencode_go" => (
            opencode_go::models_url(OPENCODE_GO_BASE_URL),
            bearer(secret),
        ),
        "openai" => (format!("{OPENAI_BASE_URL}/models"), bearer(secret)),
        "anthropic" => (
            format!("{}/v1/models", anthropic::DEFAULT_BASE_URL),
            vec![
                ("x-api-key".to_string(), secret.to_string()),
                ("anthropic-version".to_string(), "2023-06-01".to_string()),
            ],
        ),
        "chatgpt_siwc" => {
            if !Path::new(secret).is_file() {
                bail!("ChatGPT sign-in not found; sign in again in Settings -> Credentials");
            }
            let auth = SiwcAuth::new(Path::new(secret), Issuer::openai())
                .context("failed to read the ChatGPT sign-in")?;
            let token = auth
                .token()
                .await
                .context("failed to refresh the ChatGPT sign-in")?;
            let mut headers = bearer(token.expose());
            headers.extend(auth.headers());
            (format!("{OPENAI_BASE_URL}/models"), headers)
        }
        other => bail!("'{other}' has no model list to read"),
    };
    fetch_models(&url, &headers).await
}

async fn fetch_models(url: &str, headers: &[(String, String)]) -> Result<Vec<ListedModel>> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()?;
    let mut request = client.get(url);
    for (name, value) in headers {
        request = request.header(name, value);
    }
    let response = request
        .send()
        .await
        .context("could not reach the provider")?;
    let status = response.status();
    if !status.is_success() {
        bail!("the provider answered {status} when asked for its models");
    }
    let body: Value = response
        .json()
        .await
        .context("the provider's model list is not JSON")?;
    Ok(parse_models(&body))
}

/// Reads `{data: [{id, name? | display_name?}]}`, the shape OpenAI-compatible APIs and Anthropic use.
fn parse_models(body: &Value) -> Vec<ListedModel> {
    body["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|model| {
            let id = model["id"].as_str()?.to_string();
            let name = model["name"]
                .as_str()
                .or_else(|| model["display_name"].as_str())
                .unwrap_or(&id)
                .to_string();
            Some(ListedModel { id, name })
        })
        .collect()
}

/// Build an explicit `LlmClient` for a specific bound provider account.
/// Never silently falls back to another provider or to a key of the environment.
/// `thread` is the conversation: OpenCode Go refuses a request that does not name one.
pub fn build_provider_client(
    provider: &str,
    secret_or_path: &str,
    model: &str,
    thread: &ThreadId,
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
        "opencode_go" => Ok(Arc::new(
            OpenAiChatClient::new(opencode_go_config(trimmed, model, thread))
                .context("failed to initialize OpenCode Go client")?,
        )),
        "openai" => {
            let mut cfg = OpenAiChatConfig::new(OPENAI_BASE_URL, model.to_string());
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
            let mut cfg = OpenAiChatConfig::new(OPENAI_BASE_URL, model.to_string());
            cfg.provider = "chatgpt".to_string();
            cfg.token = Some(Arc::new(auth));
            Ok(Arc::new(
                OpenAiChatClient::new(cfg).context("failed to initialize ChatGPT siwc client")?,
            ))
        }
        other => bail!("unsupported provider '{other}'; allowed: {ALLOWLISTED_API_PROVIDERS:?}"),
    }
}

fn opencode_go_config(key: &str, model: &str, thread: &ThreadId) -> OpenAiChatConfig {
    let mut cfg = OpenAiChatConfig::new(OPENCODE_GO_BASE_URL, model.to_string());
    cfg.provider = "opencode-go".to_string();
    cfg.token = Some(Arc::new(StaticKey::new(
        Secret::new(key.to_string()),
        "polvo:opencode_go",
    )));
    cfg.extra_headers
        .push((OPENCODE_SESSION_HEADER.to_string(), thread.to_string()));
    cfg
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
    let client =
        build_provider_client(provider, secret_or_path, model, &"credential_check".into())?;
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
    use crate::types::default_models;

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

    #[test]
    fn every_api_provider_has_default_models() {
        for provider in ALLOWLISTED_API_PROVIDERS {
            assert!(!default_models(provider).is_empty(), "{provider}");
        }
        assert!(default_models("claude").is_empty());
    }

    #[test]
    fn reads_openai_and_anthropic_model_lists() {
        let body = serde_json::json!({ "data": [
            { "id": "glm-5.4", "name": "GLM 5.4" },
            { "id": "claude-opus-5-5", "display_name": "Claude Opus 5.5" },
            { "id": "bare" },
            { "name": "no id" },
        ] });
        let names: Vec<_> = parse_models(&body)
            .into_iter()
            .map(|m| (m.id, m.name))
            .collect();
        assert_eq!(
            names,
            [
                ("glm-5.4".into(), "GLM 5.4".into()),
                ("claude-opus-5-5".into(), "Claude Opus 5.5".into()),
                ("bare".into(), "bare".into()),
            ]
        );
    }

    #[tokio::test]
    async fn fetches_a_model_list_with_the_key() {
        use axum::{Router, http::HeaderMap, routing::get};
        let app = Router::new().route(
            "/models",
            get(|headers: HeaderMap| async move {
                if headers["authorization"] != "Bearer key" {
                    return axum::Json(serde_json::json!({}));
                }
                axum::Json(serde_json::json!({ "data": [{ "id": "m1" }] }))
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let headers = [("authorization".to_string(), "Bearer key".to_string())];
        let models = fetch_models(&format!("http://{addr}/models"), &headers)
            .await
            .unwrap();
        assert_eq!(models[0].id, "m1");
        let err = fetch_models(&format!("http://{addr}/missing"), &headers)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("404"), "{err}");
    }

    #[tokio::test]
    async fn a_coding_agent_login_has_no_model_list() {
        let err = list_provider_models("claude", "/login").await.unwrap_err();
        assert!(err.to_string().contains("no model list"), "{err}");
        let err = list_provider_models("chatgpt_siwc", "/no/such/token.json")
            .await
            .unwrap_err();
        assert!(err.to_string().contains("sign in again"), "{err}");
    }

    #[test]
    fn opencode_go_is_told_which_conversation_a_request_belongs_to() {
        let thread = "thr_1".into();
        let cfg = opencode_go_config("key", "kimi-k3.1-pro", &thread);
        let session = ("x-opencode-session".to_string(), "thr_1".to_string());
        assert_eq!(cfg.extra_headers, [session]);
    }

    #[tokio::test]
    async fn an_api_account_needs_a_model() {
        let err = check_provider("subq", "key", " ").await.unwrap_err();
        assert!(err.to_string().contains("model"), "{err}");
    }
}
