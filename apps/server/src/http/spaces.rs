use std::path::{Path, PathBuf};

use axum::Json;
use axum::extract::{Path as AxumPath, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};

use crate::http::helpers::{build_space_detail, load_space_root};
use crate::http::{AppState, authenticate, error_response};
use crate::spaces::git::{checkpoint_space, read_git_history};
use crate::spaces::schema::{bootstrap_space, load_and_validate_space, update_space_yaml};
use crate::types::{
    ApiErrorEnvelope, CreateOrOpenSpaceRequest, CreateThreadRequest, RetryPolicy,
    UpdateSpaceRequest,
};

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

    if !raw_path.join("space.yaml").is_file() {
        let title = req.name.as_deref().unwrap_or("New Space");
        if let Err(err) = bootstrap_space(&raw_path, title) {
            return error_response(
                StatusCode::BAD_REQUEST,
                ApiErrorEnvelope::new(
                    "bootstrap_failed",
                    err.to_string(),
                    RetryPolicy::AfterChange,
                ),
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

    if state
        .storage
        .list_threads(&rec.id)
        .map(|t| t.is_empty())
        .unwrap_or(false)
    {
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
                ApiErrorEnvelope::new(
                    "internal_error",
                    "Failed to look up space",
                    RetryPolicy::Safe,
                ),
            );
        }
    };
    if rec.root_path.is_empty() {
        return error_response(
            StatusCode::BAD_REQUEST,
            ApiErrorEnvelope::new(
                "not_git_space",
                "Space is not a Git space",
                RetryPolicy::Never,
            ),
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
                ApiErrorEnvelope::new(
                    "invalid_space_update",
                    e.to_string(),
                    RetryPolicy::AfterChange,
                ),
            );
        }
    };

    let _ =
        state
            .storage
            .update_space_meta(&space_id, &sy.title, &sy.main_agent, &sy.default_model);
    let _ = checkpoint_space(
        &root,
        "user",
        "Update space settings",
        Some(&["space.yaml"]),
    );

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
