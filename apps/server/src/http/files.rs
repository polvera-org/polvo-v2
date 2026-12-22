use axum::Json;
use axum::extract::{Query, State};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::http::helpers::{Space, blocking};
use crate::http::{ApiResult, AppState};
use crate::spaces::fs::{create_file, delete_file, list_files, read_file, save_file};
use crate::spaces::git::checkpoint_space;
use crate::spaces::lock::lock_agent_files;
use crate::types::{
    API_VERSION, FileListResponse, FileReadResponse, FileSaveRequest, FileSaveResponse,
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

pub async fn list_files_handler(
    State(state): State<AppState>,
    space: Space,
    Query(query): Query<FileListQuery>,
) -> ApiResult<FileListResponse> {
    blocking(move || {
        let bindings = state.storage.project_folders(&space.id);
        let entries = list_files(&space.root, &bindings, query.root.as_deref())?;
        Ok(Json(FileListResponse {
            v: API_VERSION,
            space_id: space.id,
            root: query.root,
            entries,
        }))
    })
    .await
}

pub async fn read_file_handler(
    State(state): State<AppState>,
    space: Space,
    Query(query): Query<FilePathQuery>,
) -> ApiResult<FileReadResponse> {
    blocking(move || {
        let bindings = state.storage.project_folders(&space.id);
        let file = read_file(&space.id, &space.root, &bindings, &query.root, &query.path)?;
        Ok(Json(file))
    })
    .await
}

pub async fn save_file_handler(
    State(state): State<AppState>,
    space: Space,
    Json(req): Json<FileSaveRequest>,
) -> ApiResult<FileSaveResponse> {
    blocking(move || {
        let bindings = state.storage.project_folders(&space.id);
        let _guard = lock_agent_files(&space.root);
        let saved = save_file(
            &space.id,
            &space.root,
            &bindings,
            &req.root,
            &req.path,
            &req.text,
            req.expected_revision.as_deref(),
        )?;
        record_change(&state, &space, "Edit", &req.root, &req.path);
        Ok(saved)
    })
    .await
    .map(Json)
}

pub async fn create_file_handler(
    State(state): State<AppState>,
    space: Space,
    Json(req): Json<FileSaveRequest>,
) -> ApiResult<FileSaveResponse> {
    blocking(move || {
        let bindings = state.storage.project_folders(&space.id);
        let _guard = lock_agent_files(&space.root);
        let created = create_file(
            &space.id,
            &space.root,
            &bindings,
            &req.root,
            &req.path,
            &req.text,
        )?;
        record_change(&state, &space, "Create", &req.root, &req.path);
        Ok(created)
    })
    .await
    .map(Json)
}

pub async fn delete_file_handler(
    State(state): State<AppState>,
    space: Space,
    Query(query): Query<FilePathQuery>,
) -> ApiResult<Value> {
    blocking(move || {
        let bindings = state.storage.project_folders(&space.id);
        let _guard = lock_agent_files(&space.root);
        delete_file(&space.root, &bindings, &query.root, &query.path)?;
        record_change(&state, &space, "Delete", &query.root, &query.path);
        Ok(json!({
            "v": API_VERSION,
            "deleted": format!("{}/{}", query.root, query.path),
        }))
    })
    .await
    .map(Json)
}

/// Commits a changed space file and keeps the wiki index current. Project files are the user's
/// to commit.
fn record_change(state: &AppState, space: &Space, action: &str, root: &str, path: &str) {
    if !matches!(root, "wiki" | "tasks" | "skills" | "agents") {
        return;
    }
    let rel = format!("{root}/{path}");
    let message = format!("{action} {rel}");
    let _ = checkpoint_space(&space.root, "user", &message, Some(&[rel.as_str()]));
    if root == "wiki" {
        let _ = state
            .wiki_index
            .reindex_space(&space.id, &space.root.join("wiki"));
    }
}
