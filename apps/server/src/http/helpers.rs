use std::collections::HashMap;
use std::path::{Path, PathBuf};

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

use crate::http::{AppState, error_response};
use crate::spaces::fs::SpaceFsError;
use crate::spaces::git::read_git_history;
use crate::spaces::schema::load_and_validate_space;
use crate::types::{
    API_VERSION, ApiErrorBody, ApiErrorEnvelope, ProjectBindingInfo, RetryPolicy,
    RevisionConflictEnvelope, SpaceDetailResponse, WikiIndexSummary,
};

pub(super) fn map_fs_error(err: SpaceFsError) -> Response {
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
                    message: "File was modified externally since the revision you loaded"
                        .to_string(),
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

pub(super) fn load_space_root(state: &AppState, space_id: &str) -> Result<PathBuf, Response> {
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
                ApiErrorEnvelope::new(
                    "internal_error",
                    "Failed to look up space",
                    RetryPolicy::Safe,
                ),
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

pub(super) fn project_binding_map(state: &AppState, space_id: &str) -> HashMap<String, PathBuf> {
    let mut map = HashMap::new();
    if let Ok(rows) = state.storage.list_project_bindings(space_id) {
        for (_pid, alias, local_path, _kind) in rows {
            map.insert(alias, PathBuf::from(local_path));
        }
    }
    map
}

fn resolve_project_bindings(
    space_id: &str,
    projects_yaml: &[crate::spaces::schema::ProjectYaml],
    raw_bindings: Vec<(String, String, String, String)>,
) -> (Vec<ProjectBindingInfo>, Vec<String>) {
    let binding_by_id: HashMap<String, (String, String, String)> = raw_bindings
        .into_iter()
        .map(|(pid, alias, path, kind)| (pid, (alias, path, kind)))
        .collect();

    let mut missing_bindings = Vec::new();
    let mut projects = Vec::new();
    for py in projects_yaml {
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
    (projects, missing_bindings)
}

pub(super) fn build_space_detail(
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
    let mut agents = loaded.agents;
    crate::spaces::profiles::attach_profile_ids(&state.storage, space_id, &mut agents);
    let memberships =
        crate::spaces::profiles::memberships_for_space(&state.storage, space_id, &agents);

    let threads = state.storage.list_threads(space_id).unwrap_or_default();
    let raw_bindings = state
        .storage
        .list_project_bindings(space_id)
        .unwrap_or_default();
    let (projects, missing_bindings) =
        resolve_project_bindings(space_id, &loaded.projects, raw_bindings);

    let wiki_index = state
        .wiki_index
        .reindex_space(space_id, &root.join("wiki"))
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
        agents,
        memberships,
        threads,
        projects,
        wiki_index,
        repairs: loaded.repairs,
        diagnostics: loaded.diagnostics,
        missing_bindings,
    })
}
