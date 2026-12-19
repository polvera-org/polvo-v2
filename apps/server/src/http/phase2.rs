use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;

use crate::http::{AppState, authenticate, error_response};
use crate::spaces::fs::{
    SpaceFsError, create_file, delete_file, list_files, read_file, save_file,
};
use crate::spaces::git::{
    ProjectRepoKind, checkpoint_space, detect_repo_kind, initialize_ordinary_folder_history,
    read_git_history,
};
use crate::spaces::schema::{
    AgentYaml, ProjectYaml, atomic_write, bootstrap_space, delete_agent_dir,
    load_and_validate_space, sha256_hex, slugify_id, stage_and_publish_agent, update_space_yaml,
    write_project_yaml,
};
use crate::types::{
    API_VERSION, ApiErrorBody, ApiErrorEnvelope, AttachProjectRequest, CreateAgentRequest,
    CreateOrOpenSpaceRequest, CreateThreadRequest, FileListResponse, FileSaveRequest,
    ProjectBindingInfo, RetryPolicy, RevisionConflictEnvelope, SpaceDetailResponse,
    UpdateAgentRequest, UpdateSpaceRequest, WikiIndexSummary,
};

#[derive(Debug, Deserialize)]
pub struct FileListQuery {
    pub root: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct FilePathQuery {
    pub root: String,
    pub path: String,
}

#[derive(Debug, Deserialize)]
pub struct WikiSearchQuery {
    pub q: String,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize {
    12
}

#[derive(Debug, Deserialize)]
pub struct WikiLinksQuery {
    pub path: String,
}

fn map_fs_error(err: SpaceFsError) -> Response {
    match err {
        SpaceFsError::InvalidPath => error_response(
            StatusCode::BAD_REQUEST,
            ApiErrorEnvelope::new(
                "invalid_path",
                "Path must be relative and confined to a registered root",
                RetryPolicy::Never,
            ),
        ),
        SpaceFsError::SymlinkEscape => error_response(
            StatusCode::FORBIDDEN,
            ApiErrorEnvelope::new(
                "symlink_escape",
                "Symlink escapes the registered root boundary",
                RetryPolicy::Never,
            ),
        ),
        SpaceFsError::NotFound => error_response(
            StatusCode::NOT_FOUND,
            ApiErrorEnvelope::new("not_found", "Requested file not found", RetryPolicy::Never),
        ),
        SpaceFsError::AlreadyExists => error_response(
            StatusCode::CONFLICT,
            ApiErrorEnvelope::new(
                "already_exists",
                "A file already exists at that path",
                RetryPolicy::AfterChange,
            ),
        ),
        SpaceFsError::RevisionConflict {
            current_revision,
            current_text,
        } => {
            let body = RevisionConflictEnvelope {
                v: API_VERSION,
                error: ApiErrorBody {
                    code: "revision_conflict".to_string(),
                    message: "File was modified externally since the revision you loaded".to_string(),
                    retry: RetryPolicy::AfterChange,
                    repair: Some(
                        "Reload or compare with the latest revision before saving again."
                            .to_string(),
                    ),
                    run_id: None,
                },
                current_revision,
                current_text,
            };
            (StatusCode::CONFLICT, Json(body)).into_response()
        }
        SpaceFsError::MainAgentProtected => error_response(
            StatusCode::CONFLICT,
            ApiErrorEnvelope::new(
                "main_agent_protected",
                "Cannot delete the current main agent; promote another agent first",
                RetryPolicy::AfterChange,
            ),
        ),
        SpaceFsError::InvalidConfig(msg) => error_response(
            StatusCode::BAD_REQUEST,
            ApiErrorEnvelope::new("invalid_config", msg, RetryPolicy::AfterChange),
        ),
        SpaceFsError::Io(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("io_error", e.to_string(), RetryPolicy::Safe),
        ),
    }
}

fn load_space_root(state: &AppState, space_id: &str) -> Result<PathBuf, Response> {
    let rec = match state.storage.get_space(space_id) {
        Ok(Some(r)) => r,
        Ok(None) => {
            return Err(error_response(
                StatusCode::NOT_FOUND,
                ApiErrorEnvelope::new("space_not_found", "Space not found", RetryPolicy::Never),
            ));
        }
        Err(_) => {
            return Err(error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorEnvelope::new("internal_error", "Failed to look up space", RetryPolicy::Safe),
            ));
        }
    };
    if rec.root_path.is_empty() {
        return Err(error_response(
            StatusCode::BAD_REQUEST,
            ApiErrorEnvelope::new(
                "not_git_space",
                "Space is not backed by a Git space directory",
                RetryPolicy::Never,
            ),
        ));
    }
    Ok(PathBuf::from(rec.root_path))
}

fn project_binding_map(state: &AppState, space_id: &str) -> HashMap<String, PathBuf> {
    let mut map = HashMap::new();
    if let Ok(rows) = state.storage.list_project_bindings(space_id) {
        for (_pid, alias, local_path, _kind) in rows {
            map.insert(alias, PathBuf::from(local_path));
        }
    }
    map
}

fn build_space_detail(
    state: &AppState,
    space_id: &str,
    root: &Path,
    is_clone: bool,
) -> Result<SpaceDetailResponse, Response> {
    let loaded = load_and_validate_space(root, space_id).map_err(|e| {
        error_response(
            StatusCode::BAD_REQUEST,
            ApiErrorEnvelope::new("invalid_space", e.to_string(), RetryPolicy::AfterChange),
        )
    })?;

    let agent_pairs: Vec<(String, String)> = loaded
        .agents
        .iter()
        .map(|a| (a.id.clone(), a.name.clone()))
        .collect();
    let _ = state.storage.sync_space_agents(space_id, &agent_pairs);

    let threads = state.storage.list_threads(space_id).unwrap_or_default();
    let raw_bindings = state.storage.list_project_bindings(space_id).unwrap_or_default();
    let binding_by_id: HashMap<String, (String, String, String)> = raw_bindings
        .into_iter()
        .map(|(pid, alias, path, kind)| (pid, (alias, path, kind)))
        .collect();

    let mut missing_bindings = Vec::new();
    let mut projects = Vec::new();
    for py in &loaded.projects {
        if let Some((alias, local_path, kind)) = binding_by_id.get(&py.id) {
            let p = PathBuf::from(local_path);
            let exists = p.is_dir();
            let (branch, dirty_count) = if exists {
                read_git_history(&p, space_id, Some(&py.id), kind, 1)
                    .map(|h| (Some(h.branch), h.dirty_count))
                    .unwrap_or((None, 0))
            } else {
                (None, 0)
            };
            let hint = if !exists {
                let h = format!(
                    "Project '{}' path is missing on this machine; re-attach it in Settings -> Space.",
                    py.alias
                );
                missing_bindings.push(h.clone());
                Some(h)
            } else {
                None
            };
            projects.push(ProjectBindingInfo {
                id: py.id.clone(),
                alias: alias.clone(),
                description: py.description.clone(),
                remote_url: py.remote_url.clone(),
                bound: exists,
                kind: kind.clone(),
                branch,
                dirty_count,
                missing_hint: hint,
            });
        } else {
            let hint = format!(
                "Project '{}' is not bound locally; attach its folder in Settings -> Space.",
                py.alias
            );
            missing_bindings.push(hint.clone());
            projects.push(ProjectBindingInfo {
                id: py.id.clone(),
                alias: py.alias.clone(),
                description: py.description.clone(),
                remote_url: py.remote_url.clone(),
                bound: false,
                kind: "unbound".to_string(),
                branch: None,
                dirty_count: 0,
                missing_hint: Some(hint),
            });
        }
    }

    let wiki_dir = root.join("wiki");
    let wiki_index = state
        .wiki_index
        .reindex_space(space_id, &wiki_dir)
        .unwrap_or(WikiIndexSummary {
            backend: "unavailable".to_string(),
            status: "unavailable".to_string(),
            note_count: 0,
            last_indexed_at: None,
            last_error: Some("Wiki index unavailable".to_string()),
        });

    Ok(SpaceDetailResponse {
        v: API_VERSION,
        id: space_id.to_string(),
        portable_id: loaded.space_yaml.id,
        name: loaded.space_yaml.title,
        main_agent_id: loaded.space_yaml.main_agent,
        default_model: loaded.space_yaml.default_model,
        is_clone,
        agents: loaded.agents,
        threads,
        projects,
        wiki_index,
        repairs: loaded.repairs,
        diagnostics: loaded.diagnostics,
        missing_bindings,
    })
}

pub async fn create_or_open_space_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    uri: Uri,
    Json(req): Json<CreateOrOpenSpaceRequest>,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }

    let raw_path = PathBuf::from(req.root_path.trim());
    if req.root_path.trim().is_empty() {
        return error_response(
            StatusCode::BAD_REQUEST,
            ApiErrorEnvelope::new("invalid_path", "root_path is required", RetryPolicy::Never),
        );
    }

    // If space.yaml doesn't exist yet, bootstrap a new space (rejects unrelated non-empty dir).
    if !raw_path.join("space.yaml").is_file() {
        let title = req.name.as_deref().unwrap_or("New Space");
        if let Err(err) = bootstrap_space(&raw_path, title) {
            return error_response(
                StatusCode::BAD_REQUEST,
                ApiErrorEnvelope::new("bootstrap_failed", err.to_string(), RetryPolicy::AfterChange),
            );
        }
    }

    let canon = match std::fs::canonicalize(&raw_path) {
        Ok(c) => c,
        Err(e) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                ApiErrorEnvelope::new("invalid_path", e.to_string(), RetryPolicy::Never),
            );
        }
    };

    let loaded = match load_and_validate_space(&canon, "pending") {
        Ok(l) => l,
        Err(e) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                ApiErrorEnvelope::new("invalid_space", e.to_string(), RetryPolicy::AfterChange),
            );
        }
    };

    let (rec, is_clone) = match state.storage.register_or_open_space(
        &canon.to_string_lossy(),
        &loaded.space_yaml.id,
        &loaded.space_yaml.title,
        &loaded.space_yaml.main_agent,
        &loaded.space_yaml.default_model,
    ) {
        Ok(pair) => pair,
        Err(e) => {
            return error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorEnvelope::new("internal_error", e.to_string(), RetryPolicy::Safe),
            );
        }
    };

    // Ensure main agent has at least one thread when first created
    if state.storage.list_threads(&rec.id).map(|t| t.is_empty()).unwrap_or(false) {
        let _ = state
            .storage
            .create_thread(&rec.id, &loaded.space_yaml.main_agent, "Main");
    }

    match build_space_detail(&state, &rec.id, &canon, is_clone) {
        Ok(detail) => (StatusCode::OK, Json(detail)).into_response(),
        Err(resp) => resp,
    }
}

pub async fn get_space_detail_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }
    let rec = match state.storage.get_space(&space_id) {
        Ok(Some(r)) => r,
        Ok(None) => {
            return error_response(
                StatusCode::NOT_FOUND,
                ApiErrorEnvelope::new("space_not_found", "Space not found", RetryPolicy::Never),
            );
        }
        Err(_) => {
            return error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorEnvelope::new("internal_error", "Failed to look up space", RetryPolicy::Safe),
            );
        }
    };
    if rec.root_path.is_empty() {
        return error_response(
            StatusCode::BAD_REQUEST,
            ApiErrorEnvelope::new("not_git_space", "Space is not a Git space", RetryPolicy::Never),
        );
    }
    match build_space_detail(&state, &space_id, Path::new(&rec.root_path), rec.is_clone) {
        Ok(detail) => (StatusCode::OK, Json(detail)).into_response(),
        Err(resp) => resp,
    }
}

pub async fn update_space_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
    Json(req): Json<UpdateSpaceRequest>,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };

    let sy = match update_space_yaml(
        &root,
        req.name.as_deref(),
        req.default_model.as_deref(),
        req.main_agent_id.as_deref(),
    ) {
        Ok(sy) => sy,
        Err(e) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                ApiErrorEnvelope::new("invalid_space_update", e.to_string(), RetryPolicy::AfterChange),
            );
        }
    };

    let _ = state
        .storage
        .update_space_meta(&space_id, &sy.title, &sy.main_agent, &sy.default_model);
    let _ = checkpoint_space(&root, "user", "Update space settings", Some(&["space.yaml"]));

    match build_space_detail(&state, &space_id, &root, false) {
        Ok(detail) => (StatusCode::OK, Json(detail)).into_response(),
        Err(resp) => resp,
    }
}

pub async fn create_thread_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
    Json(req): Json<CreateThreadRequest>,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    if state.storage.get_space(&space_id).ok().flatten().is_none() {
        return error_response(
            StatusCode::NOT_FOUND,
            ApiErrorEnvelope::new("space_not_found", "Space not found", RetryPolicy::Never),
        );
    }
    match state.storage.create_thread(
        &space_id,
        &req.agent_id,
        req.title.as_deref().unwrap_or("New conversation"),
    ) {
        Ok(thread) => (StatusCode::OK, Json(thread)).into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("internal_error", e.to_string(), RetryPolicy::Safe),
        ),
    }
}

pub async fn create_agent_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
    Json(req): Json<CreateAgentRequest>,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };

    let agent = match stage_and_publish_agent(&root, &space_id, &req) {
        Ok(a) => a,
        Err(e) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                ApiErrorEnvelope::new("create_agent_failed", e.to_string(), RetryPolicy::AfterChange),
            );
        }
    };

    let _ = state
        .storage
        .sync_space_agents(&space_id, &[(agent.id.clone(), agent.name.clone())]);
    let agent_rel = format!("agents/{}", agent.id);
    let _ = checkpoint_space(
        &root,
        "user",
        &format!("Add agent {}", agent.name),
        Some(&[agent_rel.as_str()]),
    );

    (StatusCode::OK, Json(agent)).into_response()
}

pub async fn update_agent_handler(
    State(state): State<AppState>,
    AxumPath((space_id, agent_id)): AxumPath<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
    Json(req): Json<UpdateAgentRequest>,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };

    let agent_dir = root.join("agents").join(&agent_id);
    let yaml_path = agent_dir.join("agent.yaml");
    let soul_path = agent_dir.join("SOUL.md");
    if !yaml_path.is_file() {
        return error_response(
            StatusCode::NOT_FOUND,
            ApiErrorEnvelope::new("agent_not_found", "Agent not found in space", RetryPolicy::Never),
        );
    }

    // Revision checks before writing anything
    let yaml_bytes = match std::fs::read(&yaml_path) {
        Ok(b) => b,
        Err(e) => return map_fs_error(SpaceFsError::Io(e)),
    };
    let current_yaml_rev = sha256_hex(&yaml_bytes);
    if let Some(exp) = &req.expected_yaml_revision {
        if exp != &current_yaml_rev {
            return map_fs_error(SpaceFsError::RevisionConflict {
                current_revision: current_yaml_rev,
                current_text: Some(String::from_utf8_lossy(&yaml_bytes).to_string()),
            });
        }
    }

    if let Some(new_soul) = &req.soul {
        let current_soul_bytes = std::fs::read(&soul_path).unwrap_or_default();
        let current_soul_rev = sha256_hex(&current_soul_bytes);
        if let Some(exp) = &req.expected_soul_revision {
            if exp != &current_soul_rev {
                return map_fs_error(SpaceFsError::RevisionConflict {
                    current_revision: current_soul_rev,
                    current_text: Some(String::from_utf8_lossy(&current_soul_bytes).to_string()),
                });
            }
        }
        if let Err(e) = atomic_write(&soul_path, new_soul.as_bytes()) {
            return map_fs_error(SpaceFsError::Io(e));
        }
    }

    let mut ay: AgentYaml = match serde_yaml::from_slice(&yaml_bytes) {
        Ok(a) => a,
        Err(e) => return map_fs_error(SpaceFsError::InvalidConfig(e.to_string())),
    };

    if let Some(v) = req.name {
        if !v.trim().is_empty() {
            ay.name = v.trim().to_string();
        }
    }
    if let Some(v) = req.role {
        ay.role = v;
    }
    if let Some(v) = req.color {
        ay.color = v;
    }
    if let Some(v) = req.shape {
        ay.shape = v;
    }
    if let Some(v) = req.avatar {
        ay.avatar = v;
    }
    if let Some(v) = req.model {
        ay.model = v;
    }
    if let Some(v) = req.use_default_model {
        ay.use_default_model = v;
    }
    if let Some(v) = req.account_alias {
        ay.account_alias = v;
    }
    if let Some(v) = req.skills {
        ay.skills = v;
    }
    if let Some(v) = req.projects {
        ay.projects = v;
    }
    if let Some(v) = req.delegates {
        ay.delegates = v;
    }
    if let Some(v) = req.credential_aliases {
        ay.credential_aliases = v;
    }

    let out_yaml = match serde_yaml::to_string(&ay) {
        Ok(s) => s,
        Err(e) => return map_fs_error(SpaceFsError::InvalidConfig(e.to_string())),
    };
    if let Err(e) = atomic_write(&yaml_path, out_yaml.as_bytes()) {
        return map_fs_error(SpaceFsError::Io(e));
    }

    let agent_rel = format!("agents/{agent_id}");
    let _ = checkpoint_space(
        &root,
        "user",
        &format!("Update agent {}", ay.name),
        Some(&[agent_rel.as_str()]),
    );

    match load_and_validate_space(&root, &space_id) {
        Ok(loaded) => match loaded.agents.into_iter().find(|a| a.id == agent_id) {
            Some(detail) => (StatusCode::OK, Json(detail)).into_response(),
            None => error_response(
                StatusCode::NOT_FOUND,
                ApiErrorEnvelope::new("agent_not_found", "Agent not found", RetryPolicy::Never),
            ),
        },
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("internal_error", e.to_string(), RetryPolicy::Safe),
        ),
    }
}

pub async fn delete_agent_handler(
    State(state): State<AppState>,
    AxumPath((space_id, agent_id)): AxumPath<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };

    if let Err(err) = delete_agent_dir(&root, &agent_id) {
        return map_fs_error(err);
    }

    let _ = checkpoint_space(&root, "user", &format!("Remove agent {agent_id}"), None);
    (StatusCode::OK, Json(serde_json::json!({ "v": API_VERSION, "deleted": agent_id }))).into_response()
}

pub async fn attach_project_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
    Json(req): Json<AttachProjectRequest>,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };

    let probe = match detect_repo_kind(Path::new(&req.local_path)) {
        Ok(p) => p,
        Err(e) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                ApiErrorEnvelope::new("project_attach_failed", e.to_string(), RetryPolicy::AfterChange),
            );
        }
    };

    let kind_str = match &probe.kind {
        ProjectRepoKind::GitRepo { .. } => "git_repo",
        ProjectRepoKind::Subfolder { .. } => "subfolder",
        ProjectRepoKind::OrdinaryFolder => {
            if let Err(e) = initialize_ordinary_folder_history(&probe.canonical_path) {
                return error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ApiErrorEnvelope::new("git_init_failed", e.to_string(), RetryPolicy::Safe),
                );
            }
            "ordinary_folder"
        }
    };

    let alias = req
        .alias
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            probe
                .canonical_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("project")
                .to_string()
        });
    let project_id = slugify_id(&alias);

    let proj_yaml = ProjectYaml {
        id: project_id.clone(),
        alias: alias.clone(),
        description: req.description.unwrap_or_default(),
        remote_url: probe.remote_url,
        extra: BTreeMap::new(),
    };

    if let Err(e) = write_project_yaml(&root, &proj_yaml) {
        return error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("internal_error", e.to_string(), RetryPolicy::Safe),
        );
    }

    if let Err(e) = state.storage.upsert_project_binding(
        &space_id,
        &project_id,
        &alias,
        &probe.canonical_path.to_string_lossy(),
        kind_str,
    ) {
        return error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("internal_error", e.to_string(), RetryPolicy::Safe),
        );
    }

    let proj_rel = format!("projects/{project_id}.yaml");
    let _ = checkpoint_space(
        &root,
        "user",
        &format!("Attach project {alias}"),
        Some(&[proj_rel.as_str()]),
    );

    match build_space_detail(&state, &space_id, &root, false) {
        Ok(detail) => (StatusCode::OK, Json(detail)).into_response(),
        Err(resp) => resp,
    }
}

pub async fn detach_project_handler(
    State(state): State<AppState>,
    AxumPath((space_id, project_id)): AxumPath<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    let _ = state.storage.delete_project_binding(&space_id, &project_id);
    (
        StatusCode::OK,
        Json(serde_json::json!({ "v": API_VERSION, "detached": project_id })),
    )
        .into_response()
}

pub async fn space_history_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    match read_git_history(&root, &space_id, None, "space", 25) {
        Ok(hist) => (StatusCode::OK, Json(hist)).into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("git_history_failed", e.to_string(), RetryPolicy::Safe),
        ),
    }
}

pub async fn project_history_handler(
    State(state): State<AppState>,
    AxumPath((space_id, project_id)): AxumPath<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }
    let bindings = state.storage.list_project_bindings(&space_id).unwrap_or_default();
    let Some((_pid, _alias, local_path, kind)) =
        bindings.into_iter().find(|(pid, _, _, _)| pid == &project_id)
    else {
        return error_response(
            StatusCode::NOT_FOUND,
            ApiErrorEnvelope::new("project_not_found", "Project binding not found", RetryPolicy::Never),
        );
    };

    match read_git_history(Path::new(&local_path), &space_id, Some(&project_id), &kind, 25) {
        Ok(hist) => (StatusCode::OK, Json(hist)).into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("git_history_failed", e.to_string(), RetryPolicy::Safe),
        ),
    }
}

pub async fn list_files_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    Query(query): Query<FileListQuery>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let bindings = project_binding_map(&state, &space_id);
    match list_files(&root, &bindings, query.root.as_deref()) {
        Ok(entries) => (
            StatusCode::OK,
            Json(FileListResponse {
                v: API_VERSION,
                space_id,
                root: query.root,
                entries,
            }),
        )
            .into_response(),
        Err(err) => map_fs_error(err),
    }
}

pub async fn read_file_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    Query(query): Query<FilePathQuery>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let bindings = project_binding_map(&state, &space_id);
    match read_file(&space_id, &root, &bindings, &query.root, &query.path) {
        Ok(res) => (StatusCode::OK, Json(res)).into_response(),
        Err(err) => map_fs_error(err),
    }
}

pub async fn save_file_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
    Json(req): Json<FileSaveRequest>,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let bindings = project_binding_map(&state, &space_id);
    let res = match save_file(
        &space_id,
        &root,
        &bindings,
        &req.root,
        &req.path,
        &req.text,
        req.expected_revision.as_deref(),
    ) {
        Ok(r) => r,
        Err(err) => return map_fs_error(err),
    };

    // Checkpoint space-internal edits (wiki, skills, agents) and refresh wiki index if wiki changed
    if matches!(req.root.as_str(), "wiki" | "skills" | "agents") {
        let rel = format!("{}/{}", req.root, req.path);
        let _ = checkpoint_space(&root, "user", &format!("Edit {rel}"), Some(&[rel.as_str()]));
        if req.root == "wiki" {
            let _ = state.wiki_index.reindex_space(&space_id, &root.join("wiki"));
        }
    }

    (StatusCode::OK, Json(res)).into_response()
}

pub async fn create_file_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
    Json(req): Json<FileSaveRequest>,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let bindings = project_binding_map(&state, &space_id);
    let res = match create_file(&space_id, &root, &bindings, &req.root, &req.path, &req.text) {
        Ok(r) => r,
        Err(err) => return map_fs_error(err),
    };

    if matches!(req.root.as_str(), "wiki" | "skills" | "agents") {
        let rel = format!("{}/{}", req.root, req.path);
        let _ = checkpoint_space(&root, "user", &format!("Create {rel}"), Some(&[rel.as_str()]));
        if req.root == "wiki" {
            let _ = state.wiki_index.reindex_space(&space_id, &root.join("wiki"));
        }
    }

    (StatusCode::OK, Json(res)).into_response()
}

pub async fn delete_file_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    Query(query): Query<FilePathQuery>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let bindings = project_binding_map(&state, &space_id);
    if let Err(err) = delete_file(&root, &bindings, &query.root, &query.path) {
        return map_fs_error(err);
    }

    if matches!(query.root.as_str(), "wiki" | "skills" | "agents") {
        let _ = checkpoint_space(
            &root,
            "user",
            &format!("Delete {}/{}", query.root, query.path),
            None,
        );
        if query.root == "wiki" {
            let _ = state.wiki_index.reindex_space(&space_id, &root.join("wiki"));
        }
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({ "v": API_VERSION, "deleted": format!("{}/{}", query.root, query.path) })),
    )
        .into_response()
}

pub async fn wiki_search_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    Query(query): Query<WikiSearchQuery>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    match state
        .wiki_index
        .search(&space_id, &root.join("wiki"), &query.q, query.limit)
    {
        Ok(res) => (StatusCode::OK, Json(res)).into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("wiki_search_failed", e.to_string(), RetryPolicy::Safe),
        ),
    }
}

pub async fn wiki_links_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    Query(query): Query<WikiLinksQuery>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    match state
        .wiki_index
        .get_links(&space_id, &root.join("wiki"), &query.path)
    {
        Ok(res) => (StatusCode::OK, Json(res)).into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("wiki_links_failed", e.to_string(), RetryPolicy::Safe),
        ),
    }
}

pub async fn wiki_reindex_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    match state.wiki_index.reindex_space(&space_id, &root.join("wiki")) {
        Ok(summary) => (StatusCode::OK, Json(summary)).into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("wiki_reindex_failed", e.to_string(), RetryPolicy::Safe),
        ),
    }
}
