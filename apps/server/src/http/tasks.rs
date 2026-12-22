use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;

use crate::http::helpers::{Space, blocking};
use crate::http::{ApiError, ApiResult, AppState};
use crate::spaces::git::checkpoint_space;
use crate::spaces::lock::lock_agent_files;
use crate::spaces::tasks::{append_comment, delete_task, list_tasks};
use crate::types::{API_VERSION, SpaceId, TaskCommentRequest, TaskId, TaskListResponse};

pub async fn list_tasks_handler(
    State(_): State<AppState>,
    space: Space,
) -> ApiResult<TaskListResponse> {
    blocking(move || {
        Ok(Json(TaskListResponse {
            v: API_VERSION,
            tasks: list_tasks(&space.root)?,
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
        commit(&space, &format!("Comment on tasks/{id}.md"), &[comments]);
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

pub async fn delete_task_handler(
    State(_): State<AppState>,
    space: Space,
    Path((_, id)): Path<(SpaceId, TaskId)>,
) -> Result<StatusCode, ApiError> {
    blocking(move || {
        let _guard = lock_agent_files(&space.root);
        let deleted = delete_task(&space.root, &id)?;
        commit(&space, &format!("Delete tasks/{id}.md"), &deleted);
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// The change is on disk by now, so a failed commit is no error for the owner. The next one that
/// names these paths takes it along.
fn commit(space: &Space, message: &str, paths: &[String]) {
    let paths: Vec<_> = paths.iter().map(String::as_str).collect();
    if let Err(err) = checkpoint_space(&space.root, "user", message, Some(&paths)) {
        tracing::warn!(error = %err, "a change of a task was not committed");
    }
}
