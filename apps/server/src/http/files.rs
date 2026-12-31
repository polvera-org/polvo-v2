use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::response::Response;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::http::attachments::picture;
use crate::http::helpers::{Space, blocking, note_tasks};
use crate::http::{ApiError, ApiResult, AppState};
use crate::spaces::fs::{
    SpaceFsError, create_file, delete_file, list_files, read_file, resolve_confined_path, save_file,
};
use crate::spaces::git::checkpoint_space;
use crate::spaces::lock::lock_agent_files;
use crate::types::{
    API_VERSION, FileListResponse, FileReadResponse, FileSaveRequest, FileSaveResponse, SpaceId,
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

/// A picture in an agent's folder, for the card of a file that the agent made and the pane it opens in. `path` starts at `agents/`.
pub(super) async fn read_agent_picture_handler(
    space: Space,
    Path((_, path)): Path<(SpaceId, String)>,
) -> Result<Response, ApiError> {
    let (_, file) = resolve_confined_path(&space.root, &HashMap::new(), "agents", &path)?;
    // An agent can write other bytes to the same name.
    picture(&file, "private, no-cache").await
}

pub async fn save_file_handler(
    State(state): State<AppState>,
    space: Space,
    Json(req): Json<FileSaveRequest>,
) -> ApiResult<FileSaveResponse> {
    let (root, path) = (req.root.clone(), req.path.clone());
    change_file(state, space, "Edit", root, path, move |space, projects| {
        save_file(
            &space.id,
            &space.root,
            projects,
            &req.root,
            &req.path,
            &req.text,
            req.expected_revision.as_deref(),
        )
    })
    .await
    .map(Json)
}

pub async fn create_file_handler(
    State(state): State<AppState>,
    space: Space,
    Json(req): Json<FileSaveRequest>,
) -> ApiResult<FileSaveResponse> {
    let (root, path) = (req.root.clone(), req.path.clone());
    change_file(
        state,
        space,
        "Create",
        root,
        path,
        move |space, projects| {
            create_file(
                &space.id,
                &space.root,
                projects,
                &req.root,
                &req.path,
                &req.text,
            )
        },
    )
    .await
    .map(Json)
}

pub async fn delete_file_handler(
    State(state): State<AppState>,
    space: Space,
    Query(FilePathQuery { root, path }): Query<FilePathQuery>,
) -> ApiResult<Value> {
    let deleted = format!("{root}/{path}");
    let (in_root, file) = (root.clone(), path.clone());
    change_file(
        state,
        space,
        "Delete",
        root,
        path,
        move |space, projects| delete_file(&space.root, projects, &in_root, &file),
    )
    .await?;
    Ok(Json(json!({ "v": API_VERSION, "deleted": deleted })))
}

/// Makes a change of the owner to a file. A changed space file is then committed, and the record of
/// the tasks follows it. Project files are the user's to commit.
async fn change_file<T: Send + 'static>(
    state: AppState,
    space: Space,
    action: &'static str,
    root: String,
    path: String,
    change: impl FnOnce(&Space, &HashMap<String, PathBuf>) -> Result<T, SpaceFsError> + Send + 'static,
) -> Result<T, ApiError> {
    blocking(move || {
        let projects = state.storage.project_folders(&space.id);
        let task = path.split('/').next().filter(|_| root == "tasks");
        let _guard = lock_agent_files(&space.root);
        if task.is_some() {
            note_tasks(&state, &space, &BTreeSet::new());
        }
        let changed = change(&space, &projects)?;
        if let Some(task) = task {
            note_tasks(&state, &space, &BTreeSet::from([task.into()]));
        }
        if matches!(
            root.as_str(),
            "wiki" | "tasks" | "workflows" | "skills" | "agents"
        ) {
            let rel = format!("{root}/{path}");
            let message = format!("{action} {rel}");
            let _ = checkpoint_space(&space.root, "user", &message, Some(&[rel.as_str()]));
        }
        Ok(changed)
    })
    .await
}
