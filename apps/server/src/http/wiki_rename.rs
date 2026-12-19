use axum::Json;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};

use crate::http::helpers::{load_space_root, map_fs_error, project_binding_map};
use crate::http::{AppState, authenticate, error_response};
use crate::spaces::git::checkpoint_space;
use crate::types::{API_VERSION, ApiErrorEnvelope, RetryPolicy};
use crate::wiki::{apply_wiki_rename, normalize_wiki_rel, preview_rename};

#[derive(Debug, Deserialize)]
pub struct WikiRenameQuery {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Deserialize)]
pub struct WikiRenameRequest {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Serialize)]
struct WikiRenamePatch {
    path: String,
    expected_revision: String,
    updated_text: String,
}

#[derive(Debug, Serialize)]
struct WikiRenamePreviewResponse {
    v: u32,
    space_id: String,
    from: String,
    to: String,
    patches: Vec<WikiRenamePatch>,
}

pub async fn wiki_rename_preview_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    Query(query): Query<WikiRenameQuery>,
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
    let from = match normalize_wiki_rel(&query.from) {
        Ok(v) => v,
        Err(e) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                ApiErrorEnvelope::new("invalid_wiki_path", e.to_string(), RetryPolicy::Never),
            );
        }
    };
    let to = match normalize_wiki_rel(&query.to) {
        Ok(v) => v,
        Err(e) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                ApiErrorEnvelope::new("invalid_wiki_path", e.to_string(), RetryPolicy::Never),
            );
        }
    };
    match preview_rename(&root.join("wiki"), &from, &to) {
        Ok(patches) => (
            StatusCode::OK,
            Json(WikiRenamePreviewResponse {
                v: API_VERSION,
                space_id,
                from,
                to,
                patches: patches
                    .into_iter()
                    .map(|p| WikiRenamePatch {
                        path: format!("wiki/{}", p.path),
                        expected_revision: p.expected_revision,
                        updated_text: p.updated_text,
                    })
                    .collect(),
            }),
        )
            .into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new(
                "wiki_rename_preview_failed",
                e.to_string(),
                RetryPolicy::Safe,
            ),
        ),
    }
}

pub async fn wiki_rename_apply_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
    Json(req): Json<WikiRenameRequest>,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let bindings = project_binding_map(&state, &space_id);
    match apply_wiki_rename(&space_id, &root, &bindings, &req.from, &req.to) {
        Ok(paths) => {
            let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
            let _ = checkpoint_space(&root, "user", "Rename wiki note", Some(&refs));
            let _ = state
                .wiki_index
                .reindex_space(&space_id, &root.join("wiki"));
            (
                StatusCode::OK,
                Json(serde_json::json!({ "v": API_VERSION, "space_id": space_id, "paths": paths })),
            )
                .into_response()
        }
        Err(err) => map_fs_error(err),
    }
}
