use super::protocol::ApiErrorBody;
use crate::types::{SpaceId, WikiSearchBackend, WikiSearchState};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileEntry {
    pub root: String, // "projects" | "wiki" | "tasks" | "workflows" | "skills" | "agents"
    pub path: String, // relative to root, e.g. "index.md" or "atlas/README.md"
    pub full_path: String, // logical path e.g. "wiki/index.md"
    /// In bytes, only for the root `agents`: the chat shows it on a file that an agent made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileListResponse {
    pub v: u32,
    pub space_id: SpaceId,
    pub root: Option<String>,
    pub entries: Vec<FileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileReadResponse {
    pub v: u32,
    pub space_id: SpaceId,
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
    pub space_id: SpaceId,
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
    pub space_id: SpaceId,
    pub query: String,
    pub backend: WikiSearchBackend,
    /// The state of qmd in this space. `ready` with `sqlite_fts` means qmd refused this query.
    pub status: WikiSearchState,
    pub hits: Vec<WikiSearchHit>,
}

/// Whether this Polvo has qmd, and the install in progress.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WikiSearchSetup {
    pub v: u32,
    pub state: WikiSearchState,
    /// What the install does now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub download_bytes: u64,
    pub disk_bytes: u64,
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
    pub space_id: SpaceId,
    pub path: String,
    pub outgoing: Vec<WikiLinkItem>,
    pub backlinks: Vec<WikiLinkItem>,
    pub unresolved: Vec<WikiLinkItem>,
    pub related: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WikiGraphNote {
    /// Starts with `wiki/`, like the paths of the links.
    pub path: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WikiGraphResponse {
    pub v: u32,
    pub space_id: SpaceId,
    pub notes: Vec<WikiGraphNote>,
    pub links: Vec<WikiLinkItem>,
}

// ---------------------------------------------------------------------------
// Types for provider accounts, service credentials, space Git auth, usage
// ---------------------------------------------------------------------------

/// One folder in a listing of `GET /api/v1/folders`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FolderEntry {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FolderListResponse {
    pub v: u32,
    /// The folder listed: the one asked for, or its nearest existing parent.
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub folders: Vec<FolderEntry>,
}
