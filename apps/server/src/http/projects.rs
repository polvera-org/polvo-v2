use std::collections::BTreeMap;
use std::path::Path;

use axum::Json;
use axum::extract::{Path as AxumPath, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};

use crate::http::helpers::{build_space_detail, load_space_root};
use crate::http::{AppState, authenticate, error_response};
use crate::spaces::git::{
    ProjectRepoKind, checkpoint_space, detect_repo_kind, initialize_ordinary_folder_history,
    read_git_history,
};
use crate::spaces::schema::{ProjectYaml, slugify_id, write_project_yaml};
use crate::types::{API_VERSION, ApiErrorEnvelope, AttachProjectRequest, RetryPolicy};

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
                ApiErrorEnvelope::new(
                    "project_attach_failed",
                    e.to_string(),
                    RetryPolicy::AfterChange,
                ),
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

pub async fn project_history_handler(
    State(state): State<AppState>,
    AxumPath((space_id, project_id)): AxumPath<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }
    let bindings = state
        .storage
        .list_project_bindings(&space_id)
        .unwrap_or_default();
    let Some((_pid, _alias, local_path, kind)) = bindings
        .into_iter()
        .find(|(pid, _, _, _)| pid == &project_id)
    else {
        return error_response(
            StatusCode::NOT_FOUND,
            ApiErrorEnvelope::new(
                "project_not_found",
                "Project binding not found",
                RetryPolicy::Never,
            ),
        );
    };

    match read_git_history(
        Path::new(&local_path),
        &space_id,
        Some(&project_id),
        &kind,
        25,
    ) {
        Ok(hist) => (StatusCode::OK, Json(hist)).into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("git_history_failed", e.to_string(), RetryPolicy::Safe),
        ),
    }
}
