use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const API_VERSION: u32 = 1;
pub const PRINCIPAL_OWNER: &str = "owner";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RetryPolicy {
    Safe,
    AfterChange,
    Never,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApiErrorBody {
    pub code: String,
    pub message: String,
    pub retry: RetryPolicy,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repair: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApiErrorEnvelope {
    pub v: u32,
    pub error: ApiErrorBody,
}

impl ApiErrorEnvelope {
    pub fn new(
        code: impl Into<String>,
        message: impl Into<String>,
        retry: RetryPolicy,
    ) -> Self {
        Self {
            v: API_VERSION,
            error: ApiErrorBody {
                code: code.into(),
                message: message.into(),
                retry,
                repair: None,
                run_id: None,
            },
        }
    }

    pub fn with_repair(mut self, repair: impl Into<String>) -> Self {
        self.error.repair = Some(repair.into());
        self
    }

    pub fn with_run_id(mut self, run_id: impl Into<String>) -> Self {
        self.error.run_id = Some(run_id.into());
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PrereqStatus {
    Ok,
    Missing,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Prerequisite {
    pub status: PrereqStatus,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HealthPrerequisites {
    pub docker: Prerequisite,
    pub template: Prerequisite,
    pub crabd: Prerequisite,
    pub provider_key: Prerequisite,
    pub data_dir: Prerequisite,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HealthResponse {
    pub v: u32,
    pub version: String,
    pub prerequisites: HealthPrerequisites,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PairRequest {
    pub code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PairResponse {
    pub v: u32,
    pub authenticated: bool,
    pub principal: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentInfo {
    pub id: String,
    pub space_id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThreadInfo {
    pub id: String,
    pub space_id: String,
    pub agent_id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_session_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpaceInfo {
    pub id: String,
    pub name: String,
    pub agents: Vec<AgentInfo>,
    pub threads: Vec<ThreadInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpacesResponse {
    pub v: u32,
    pub spaces: Vec<SpaceInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MessageRecord {
    pub id: String,
    pub space_id: String,
    pub thread_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    pub role: String,
    pub text: String,
    pub status: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RunOutcome {
    Succeeded,
    Failed,
    Cancelled,
    Interrupted,
    SandboxLost,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RunError {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RunRecord {
    pub id: String,
    pub space_id: String,
    pub thread_id: String,
    pub agent_id: String,
    pub user_message_id: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<RunOutcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RunError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<u64>,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolRecord {
    pub tool_call_id: String,
    pub run_id: String,
    pub name: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_error: Option<bool>,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThreadSnapshot {
    pub v: u32,
    pub space_id: String,
    pub cursor: i64,
    pub thread: ThreadInfo,
    pub messages: Vec<MessageRecord>,
    pub runs: Vec<RunRecord>,
    pub tools: Vec<ToolRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum CommandRequest {
    Send {
        v: u32,
        space_id: String,
        thread_id: String,
        request_id: String,
        text: String,
    },
    Cancel {
        v: u32,
        space_id: String,
        run_id: String,
        request_id: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SendAck {
    pub v: u32,
    pub space_id: String,
    pub request_id: String,
    pub message_id: String,
    pub run_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CancelAck {
    pub v: u32,
    pub space_id: String,
    pub request_id: String,
    pub run_id: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EventEnvelope {
    pub v: u32,
    pub space_id: String,
    pub cursor: i64,
    pub thread_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    pub kind: String,
    pub data: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MessageDeltaData {
    pub message_id: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MessageCompletedData {
    pub message_id: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolStartedData {
    pub tool_call_id: String,
    pub name: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolFinishedData {
    pub tool_call_id: String,
    pub is_error: bool,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RunUsageData {
    pub input_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RunFinishedData {
    pub outcome: RunOutcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RunError>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StreamResetData {
    pub reason: String,
    pub current_cursor: i64,
}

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
// Phase 2 types: Git spaces, agents, projects, root-confined files, history, wiki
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CreateAgentRequest {
    pub name: String,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub shape: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub soul: Option<String>,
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
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AttachProjectRequest {
    pub local_path: String,
    #[serde(default)]
    pub alias: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileEntry {
    pub root: String, // "projects" | "wiki" | "skills" | "agents"
    pub path: String, // relative to root, e.g. "index.md" or "atlas/README.md"
    pub full_path: String, // logical path e.g. "wiki/index.md"
    pub is_dir: bool,
    pub size_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileListResponse {
    pub v: u32,
    pub space_id: String,
    pub root: Option<String>,
    pub entries: Vec<FileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileReadResponse {
    pub v: u32,
    pub space_id: String,
    pub root: String,
    pub path: String,
    pub revision: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub size_bytes: u64,
    pub is_binary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileSaveRequest {
    pub root: String,
    pub path: String,
    pub text: String,
    #[serde(default)]
    pub expected_revision: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileSaveResponse {
    pub v: u32,
    pub space_id: String,
    pub root: String,
    pub path: String,
    pub revision: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RevisionConflictEnvelope {
    pub v: u32,
    pub error: ApiErrorBody,
    pub current_revision: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WikiSearchHit {
    pub path: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    pub score: f64,
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WikiSearchResponse {
    pub v: u32,
    pub space_id: String,
    pub query: String,
    pub backend: String,
    pub status: String,
    pub hits: Vec<WikiSearchHit>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WikiLinkItem {
    pub source_path: String,
    pub raw_target: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved_path: Option<String>,
    pub status: String, // "resolved" | "unresolved" | "ambiguous"
    pub display_text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WikiLinksResponse {
    pub v: u32,
    pub space_id: String,
    pub path: String,
    pub outgoing: Vec<WikiLinkItem>,
    pub backlinks: Vec<WikiLinkItem>,
    pub unresolved: Vec<WikiLinkItem>,
    pub related: Vec<String>,
}

// ---------------------------------------------------------------------------
// Phase 4 types: Provider accounts, service credentials, space Git auth, usage
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProviderAccountInfo {
    pub id: String,
    pub provider: String,
    pub alias: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub billing_space_id: Option<String>,
    pub monthly_fee_cents: i64,
    pub currency: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub billing_month: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpsertProviderAccountRequest {
    pub provider: String,
    pub alias: String,
    pub secret: String,
    #[serde(default)]
    pub billing_space_id: Option<String>,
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
    pub space_id: String,
    pub alias: String,
    pub upstream_origin: String,
    pub scheme: String,
    pub header_name: String,
    pub created_at: String,
    pub updated_at: String,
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
    pub space_id: String,
    pub connected: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_host: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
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
    pub space_id: String,
    pub agent_id: String,
    pub thread_id: String,
    pub run_id: String,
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
pub struct SpaceUsageSummaryResponse {
    pub v: u32,
    pub space_id: String,
    pub total_input_tokens: u64,
    pub total_output_tokens: u64,
    pub total_reported_cost_nanousd: i64,
    pub monthly_subscription_cents: i64,
    pub active_runs: usize,
    pub records: Vec<UsageRecord>,
}
