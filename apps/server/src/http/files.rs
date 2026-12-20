use axum::Json;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;

use crate::http::helpers::{load_space_root, map_fs_error, project_binding_map};
use crate::http::{AppState, authenticate};
use crate::spaces::fs::{create_file, delete_file, list_files, read_file, save_file};
use crate::spaces::git::checkpoint_space;
use crate::spaces::lock::lock_agent_files;
use crate::types::{API_VERSION, FileListResponse, FileSaveRequest};

#[derive(Debug, Deserialize)]
pub struct FileListQuery {
    pub root: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct FilePathQuery {
    pub root: String,
    pub path: String,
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
    let _guard = lock_agent_files(&root);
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

    if matches!(req.root.as_str(), "wiki" | "skills" | "agents") {
        let rel = format!("{}/{}", req.root, req.path);
        let _ = checkpoint_space(&root, "user", &format!("Edit {rel}"), Some(&[rel.as_str()]));
        if req.root == "wiki" {
            let _ = state
                .wiki_index
                .reindex_space(&space_id, &root.join("wiki"));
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
    let _guard = lock_agent_files(&root);
    let res = match create_file(&space_id, &root, &bindings, &req.root, &req.path, &req.text) {
        Ok(r) => r,
        Err(err) => return map_fs_error(err),
    };

    if matches!(req.root.as_str(), "wiki" | "skills" | "agents") {
        let rel = format!("{}/{}", req.root, req.path);
        let _ = checkpoint_space(
            &root,
            "user",
            &format!("Create {rel}"),
            Some(&[rel.as_str()]),
        );
        if req.root == "wiki" {
            let _ = state
                .wiki_index
                .reindex_space(&space_id, &root.join("wiki"));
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
    let _guard = lock_agent_files(&root);
    if let Err(err) = delete_file(&root, &bindings, &query.root, &query.path) {
        return map_fs_error(err);
    }

    if matches!(query.root.as_str(), "wiki" | "skills" | "agents") {
        let rel = format!("{}/{}", query.root, query.path);
        let _ = checkpoint_space(
            &root,
            "user",
            &format!("Delete {rel}"),
            Some(&[rel.as_str()]),
        );
        if query.root == "wiki" {
            let _ = state
                .wiki_index
                .reindex_space(&space_id, &root.join("wiki"));
        }
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "v": API_VERSION,
            "deleted": format!("{}/{}", query.root, query.path),
        })),
    )
        .into_response()
}
