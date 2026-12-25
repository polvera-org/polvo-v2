use axum::Json;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::Response;

use crate::http::attachments::{AttachQuery, Attachment, picture, save_upload};
use crate::http::helpers::{Space, blocking};
use crate::http::{ApiError, ApiResult, AppState};
use crate::spaces::git::checkpoint_space;
use crate::spaces::lock::lock_agent_files;
use crate::spaces::task_changes::note_task_changes;
use crate::spaces::tasks::{append_comment, delete_task, file_of_task, list_tasks, uploads_folder};
use crate::types::{API_VERSION, SpaceId, TaskCommentRequest, TaskId, TaskListResponse};

/// Uploads go to the Git of the space, which keeps them for ever.
const MAX_UPLOAD: usize = 25 << 20;

pub async fn list_tasks_handler(
    State(state): State<AppState>,
    space: Space,
) -> ApiResult<TaskListResponse> {
    blocking(move || {
        let mut tasks = list_tasks(&space.root)?;
        let mut chats = state
            .storage
            .chats_of_tasks(&space.id)
            .map_err(ApiError::internal)?;
        for task in &mut tasks {
            task.chats = chats.remove(&task.id).unwrap_or_default();
        }
        Ok(Json(TaskListResponse {
            v: API_VERSION,
            tasks,
            space_id: space.id,
        }))
    })
    .await
}

pub async fn comment_on_task_handler(
    State(_): State<AppState>,
    space: Space,
    Path((_, id)): Path<(SpaceId, TaskId)>,
    Json(req): Json<TaskCommentRequest>,
) -> Result<StatusCode, ApiError> {
    let text = req.text.trim().to_string();
    if text.is_empty() {
        return Err(ApiError::invalid("empty_comment", "Write a comment first"));
    }
    blocking(move || {
        let _guard = lock_agent_files(&space.root);
        let comments = append_comment(&space.root, &id, &text, chrono::Utc::now())?;
        commit(&space, &format!("Comment on tasks/{id}"), &comments);
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

pub async fn delete_task_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, id)): Path<(SpaceId, TaskId)>,
) -> Result<StatusCode, ApiError> {
    blocking(move || {
        let _guard = lock_agent_files(&space.root);
        let done = note_task_changes(&state.storage, &space.id, &space.root, None);
        state.turns.tasks_done(&space.id, &done);
        let deleted = delete_task(&space.root, &id)?;
        let done = note_task_changes(&state.storage, &space.id, &space.root, Some(&id));
        state.turns.tasks_done(&space.id, &done);
        commit(&space, &format!("Delete tasks/{id}"), &deleted);
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// Saves the body as a new file of the task. It never replaces an earlier file.
pub(super) async fn add_task_file_handler(
    State(_): State<AppState>,
    space: Space,
    Path((_, id)): Path<(SpaceId, TaskId)>,
    Query(query): Query<AttachQuery>,
    body: Body,
) -> ApiResult<Attachment> {
    let folder = uploads_folder(&space.root, &id)?;
    let name = save_upload(&folder, &query.name, body, Some(MAX_UPLOAD)).await?;
    blocking(move || {
        let _guard = lock_agent_files(&space.root);
        let path = format!("tasks/{id}/files/{name}");
        commit(&space, &format!("Add {path}"), &path);
        let folder = format!("/workspace/tasks/{id}/files");
        Ok(Json(Attachment::new(&folder, name)))
    })
    .await
}

/// A picture in the folder of a task, for the page to show it.
pub(super) async fn read_task_picture_handler(
    State(_): State<AppState>,
    space: Space,
    Path((_, id, path)): Path<(SpaceId, TaskId, String)>,
) -> Result<Response, ApiError> {
    // An agent can write other bytes to the same name.
    picture(&file_of_task(&space.root, &id, &path)?, "private, no-cache").await
}

/// The change is on disk by now, so a failed commit is no error for the owner. The next one that
/// names this path takes it along.
fn commit(space: &Space, message: &str, path: &str) {
    if let Err(err) = checkpoint_space(&space.root, "user", message, Some(&[path])) {
        tracing::warn!(error = %err, "a change of a task was not committed");
    }
}
