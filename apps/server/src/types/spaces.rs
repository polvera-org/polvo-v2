use super::protocol::ThreadInfo;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone)]
pub struct SpaceRecord {
    pub id: String,
    pub name: String,
    pub project_dir: String,
    pub readonly_dir: String,
    pub root_path: String,
    pub portable_id: String,
    pub main_agent_id: String,
    pub default_model: String,
    pub is_clone: bool,
    pub next_cursor: i64,
    pub min_cursor: i64,
    pub created_at: String,
}

// ---------------------------------------------------------------------------
// Types for Git spaces, agents, projects, root-confined files, history, wiki
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiagnosticItem {
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    pub severity: String, // "error" | "warning" | "repaired"
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentDetail {
    pub id: String,
    pub space_id: String,
    pub name: String,
    pub role: String,
    pub is_main: bool,
    pub color: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    pub model: String,
    pub use_default_model: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_alias: Option<String>,
    #[serde(default = "default_agent_harness")]
    pub harness: String,
    #[serde(default)]
    pub fallbacks: Vec<ModelFallback>,
    pub skills: Vec<String>,
    pub projects: Vec<String>,
    pub delegates: Vec<String>,
    pub credential_aliases: Vec<String>,
    pub soul: String,
    pub soul_revision: String,
    pub yaml_revision: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile_id: Option<String>,
}

fn default_agent_harness() -> String {
    "crab".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelFallback {
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_alias: Option<String>,
    #[serde(default = "default_agent_harness")]
    pub harness: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectBindingInfo {
    pub id: String,
    pub alias: String,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote_url: Option<String>,
    pub bound: bool,
    pub kind: String, // "git_repo" | "ordinary_folder" | "subfolder" | "unbound"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub dirty_count: usize,
    pub missing_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GitCommitSummary {
    pub sha: String,
    pub short_sha: String,
    pub summary: String,
    pub author: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GitHistoryResponse {
    pub v: u32,
    pub space_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    pub kind: String, // "space" | "git_repo" | "ordinary_folder" | "subfolder"
    pub branch: String,
    pub dirty_count: usize,
    pub ahead: usize,
    pub behind: usize,
    pub has_remote: bool,
    pub paused: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_hint: Option<String>,
    pub commits: Vec<GitCommitSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WikiIndexSummary {
    pub backend: String,
    pub status: String,
    pub note_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_indexed_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpaceDetailResponse {
    pub v: u32,
    pub id: String,
    pub portable_id: String,
    pub name: String,
    pub main_agent_id: String,
    pub default_model: String,
    pub is_clone: bool,
    pub agents: Vec<AgentDetail>,
    pub threads: Vec<ThreadInfo>,
    pub projects: Vec<ProjectBindingInfo>,
    pub wiki_index: WikiIndexSummary,
    pub repairs: Vec<String>,
    pub diagnostics: Vec<DiagnosticItem>,
    pub missing_bindings: Vec<String>,
    #[serde(default)]
    pub memberships: Vec<AgentMembershipGroup>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentMembership {
    pub space_id: String,
    pub name: String,
    pub assigned: bool,
    pub main: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentMembershipGroup {
    pub agent_id: String,
    pub spaces: Vec<AgentMembership>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CreateOrOpenSpaceRequest {
    pub root_path: String,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateSpaceRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub main_agent_id: Option<String>,
    #[serde(default)]
    pub default_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CreateThreadRequest {
    pub agent_id: String,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct CreateAgentRequest {
    /// Stable agent id. When omitted, the writer derives a slug from `name`.
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub role: Option<String>,
    /// Alias for `role` used by Polvo's create-agent tool.
    #[serde(default)]
    pub purpose: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub shape: Option<String>,
    /// Seed used to derive a stable character when shape/color are omitted.
    #[serde(default)]
    pub character_seed: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub soul: Option<String>,
    /// Alias for `soul` used by Polvo's create-agent tool.
    #[serde(default)]
    pub personality: Option<String>,
    #[serde(default)]
    pub skills: Option<Vec<String>>,
    #[serde(default)]
    pub projects: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateAgentRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub shape: Option<Option<String>>,
    #[serde(default)]
    pub avatar: Option<Option<String>>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub use_default_model: Option<bool>,
    #[serde(default)]
    pub account_alias: Option<Option<String>>,
    #[serde(default)]
    pub harness: Option<String>,
    #[serde(default)]
    pub fallbacks: Option<Vec<ModelFallback>>,
    #[serde(default)]
    pub skills: Option<Vec<String>>,
    #[serde(default)]
    pub projects: Option<Vec<String>>,
    #[serde(default)]
    pub delegates: Option<Vec<String>>,
    #[serde(default)]
    pub credential_aliases: Option<Vec<String>>,
    #[serde(default)]
    pub soul: Option<String>,
    #[serde(default)]
    pub expected_soul_revision: Option<String>,
    #[serde(default)]
    pub expected_yaml_revision: Option<String>,
    #[serde(default)]
    pub space_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AttachProjectRequest {
    pub local_path: String,
    #[serde(default)]
    pub alias: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentLink {
    pub space_id: String,
    pub agent_id: String,
    pub profile_id: String,
    pub last_synced_revision: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectBinding {
    pub project_id: String,
    pub alias: String,
    pub local_path: String,
    pub kind: String,
}
