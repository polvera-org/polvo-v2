use std::path::PathBuf;

use super::protocol::ThreadInfo;
use crate::types::{AgentId, SpaceId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone)]
pub struct SpaceRecord {
    pub id: SpaceId,
    pub name: String,
    pub project_dir: String,
    pub readonly_dir: String,
    pub root_path: String,
    pub portable_id: String,
    pub main_agent_id: AgentId,
    pub default_model: String,
    pub is_clone: bool,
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
    pub id: AgentId,
    pub space_id: SpaceId,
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
    pub delegates: Vec<AgentId>,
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
    /// The attached folder on this machine; none while unbound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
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
    pub space_id: SpaceId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    pub kind: String, // "space" | "git_repo" | "ordinary_folder" | "subfolder"
    pub branch: String,
    /// Only in the history of the space.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dirty_count: Option<usize>,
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
    pub id: SpaceId,
    pub portable_id: String,
    pub name: String,
    pub main_agent_id: AgentId,
    pub default_model: String,
    /// Whether the sandboxes of this space reach the network.
    pub network: bool,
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
    pub space_id: SpaceId,
    pub name: String,
    pub assigned: bool,
    pub main: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<AgentId>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentMembershipGroup {
    pub agent_id: AgentId,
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
    pub main_agent_id: Option<AgentId>,
    #[serde(default)]
    pub default_model: Option<String>,
    #[serde(default)]
    pub network: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CreateThreadRequest {
    pub agent_id: AgentId,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct CreateAgentRequest {
    /// Stable agent id. When omitted, the writer derives a slug from `name`.
    #[serde(default)]
    pub id: Option<AgentId>,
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
    #[serde(default, deserialize_with = "null_clears")]
    pub shape: Option<Option<String>>,
    #[serde(default, deserialize_with = "null_clears")]
    pub avatar: Option<Option<String>>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub use_default_model: Option<bool>,
    #[serde(default, deserialize_with = "null_clears")]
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
    pub delegates: Option<Vec<AgentId>>,
    #[serde(default)]
    pub credential_aliases: Option<Vec<String>>,
    #[serde(default)]
    pub soul: Option<String>,
    #[serde(default)]
    pub expected_soul_revision: Option<String>,
    #[serde(default)]
    pub expected_yaml_revision: Option<String>,
    #[serde(default)]
    pub space_ids: Option<Vec<SpaceId>>,
}

/// `null` clears the field. Without this, serde reads it as a field that was not sent.
fn null_clears<'de, D: serde::Deserializer<'de>>(
    value: D,
) -> Result<Option<Option<String>>, D::Error> {
    Deserialize::deserialize(value).map(Some)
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
    pub space_id: SpaceId,
    pub agent_id: AgentId,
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

impl ProjectBinding {
    /// The attached folder. Agents can replace a project inside another one with a link to any
    /// folder of the host, so a path that no longer leads to itself gives nothing.
    pub fn folder(&self) -> Option<PathBuf> {
        let path = PathBuf::from(&self.local_path);
        let real = path.canonicalize().ok()?;
        (real == path && path.is_dir()).then_some(path)
    }
}
