use crate::types::{AgentId, RunId, SpaceId, ThreadId};
use serde::{Deserialize, Serialize};

/// The models an API account offers until its owner picks others. A coding-agent login has none:
/// the web app knows the models of Claude Code and Antigravity.
pub fn default_models(provider: &str) -> &'static [&'static str] {
    match provider {
        "opencode_go" => &[
            "glm-5.4",
            "kimi-k3.1-pro",
            "minimax-m4",
            "deepseek-v4.1-flash",
            "qwen4-max",
            "subq-savant-1.4-free",
        ],
        "openrouter" => &[
            "openrouter/auto",
            "anthropic/claude-sonnet-5.6",
            "openai/gpt-6.3-astra",
            "deepseek/deepseek-v4.1-flash-1214",
        ],
        "subq" => &["subq-savant-latest", "subq-snap-latest"],
        "openai" | "chatgpt_siwc" => &["gpt-6.3-astra", "gpt-6-luna"],
        "anthropic" => &["claude-sonnet-5-5", "claude-opus-5-5", "claude-haiku-5-5"],
        _ => &[],
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProviderAccountInfo {
    pub id: String,
    pub provider: String,
    pub alias: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub billing_space_id: Option<SpaceId>,
    pub monthly_fee_cents: i64,
    pub currency: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub billing_month: Option<String>,
    /// The model ids the account offers: the owner's pick, else its provider's defaults.
    /// Empty for a coding-agent login, whose models the web app knows.
    pub models: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// `PATCH /api/v1/credentials/providers/{id}`: changes what is given, without signing in again.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateProviderAccountRequest {
    #[serde(default)]
    pub monthly_fee_cents: Option<i64>,
    #[serde(default)]
    pub models: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderAccountSecret {
    pub provider: String,
    pub alias: String,
    pub encrypted_secret: String,
}

/// The model that `POST /api/v1/credentials/providers/{id}/check` asks.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CheckProviderAccountRequest {
    #[serde(default)]
    pub model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpsertProviderAccountRequest {
    pub provider: String,
    pub alias: String,
    pub secret: String,
    #[serde(default)]
    pub billing_space_id: Option<SpaceId>,
    #[serde(default)]
    pub monthly_fee_cents: i64,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub billing_month: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServiceCredentialInfo {
    pub id: String,
    pub space_id: SpaceId,
    pub alias: String,
    /// The environment variable that holds the secret.
    pub variable: String,
    pub upstream_origin: String,
    pub scheme: String,
    pub header_name: String,
    pub created_at: String,
    pub updated_at: String,
}

/// The environment variable of a service credential: `my-api` is `MY_API`.
pub fn variable_name(alias: &str) -> String {
    let mut name: String = alias
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    if name.starts_with(|c: char| c.is_ascii_digit()) {
        name.insert(0, '_');
    }
    name
}

/// A stored service credential with its encrypted secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceCredentialSecret {
    pub alias: String,
    pub upstream_origin: String,
    pub scheme: String,
    pub header_name: String,
    pub encrypted_secret: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpsertServiceCredentialRequest {
    pub alias: String,
    pub upstream_origin: String,
    pub scheme: String, // "bearer" | "api_key_header" | "basic"
    #[serde(default)]
    pub header_name: Option<String>,
    pub secret: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpaceGitAuthInfo {
    pub space_id: SpaceId,
    pub connected: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_host: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpaceGitAuthSecret {
    pub provider_host: String,
    pub username: String,
    pub encrypted_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpsertSpaceGitAuthRequest {
    pub provider_host: String,
    #[serde(default)]
    pub username: Option<String>,
    pub token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UsageRecord {
    pub dedupe_key: String,
    pub space_id: SpaceId,
    pub agent_id: AgentId,
    pub thread_id: ThreadId,
    pub run_id: RunId,
    pub provider: String,
    pub account_alias: String,
    pub served_model: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_nanousd: Option<i64>,
    pub cost_provenance: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OverviewAgentActivity {
    pub agent_id: AgentId,
    pub thread_id: ThreadId,
    pub run_id: RunId,
    pub status: String,
    pub started_at: Option<String>,
    pub task: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpaceUsageSummaryResponse {
    pub v: u32,
    pub space_id: SpaceId,
    pub total_input_tokens: u64,
    pub total_output_tokens: u64,
    #[serde(default)]
    pub total_cache_read_tokens: u64,
    #[serde(default)]
    pub total_cache_write_tokens: u64,
    pub total_reported_cost_nanousd: i64,
    pub monthly_subscription_cents: i64,
    #[serde(default)]
    pub month_reported_cost_nanousd: i64,
    #[serde(default)]
    pub cost_partial: bool,
    pub active_runs: usize,
    #[serde(default)]
    pub as_of: String,
    #[serde(default)]
    pub timezone: String,
    #[serde(default)]
    pub month_start: String,
    #[serde(default)]
    pub month_end: String,
    #[serde(default)]
    pub active_agents: Vec<OverviewAgentActivity>,
    #[serde(default)]
    pub waiting_agents: Vec<OverviewAgentActivity>,
    pub records: Vec<UsageRecord>,
}
