use std::path::PathBuf;
use std::time::Duration;

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use futures_util::stream;
use serde::Deserialize;
use tracing::warn;

use crate::chat_folders;
use crate::http::context::context_summary_for;
use crate::http::helpers::{blocking, find_space};
use crate::http::security::{Principal, authenticate};
use crate::http::{ApiError, ApiResult, AppState};
use crate::message_queue;
use crate::spaces::watch::FileWatch;
use crate::storage::{Messages, Sent, payload_hash};
use crate::types::{
    API_VERSION, CommandRequest, EventEnvelope, QueuedMessage, QueuedMessageId, SpaceId,
    SpacesResponse, ThreadId, ThreadSnapshot,
};

pub(super) async fn list_spaces_handler(
    State(state): State<AppState>,
) -> ApiResult<SpacesResponse> {
    let spaces = state
        .storage
        .list_spaces()
        .map_err(|_| ApiError::internal("Failed to list spaces"))?;
    Ok(Json(SpacesResponse {
        v: API_VERSION,
        spaces,
    }))
}

#[derive(Deserialize)]
pub(super) struct MessagesQuery {
    before: Option<String>,
    from: Option<String>,
}

/// The last messages of a chat. With `before`, the ones before that message, for a reader who
/// scrolls up. With `from`, that message and all after it, for a page that has them and opens its
/// stream again.
pub(super) async fn get_thread_snapshot_handler(
    State(state): State<AppState>,
    Path((space_id, thread_id)): Path<(SpaceId, ThreadId)>,
    Query(query): Query<MessagesQuery>,
) -> ApiResult<ThreadSnapshot> {
    blocking(move || {
        let older = query.before.is_some();
        let which = match (query.before, query.from) {
            (Some(id), _) => Messages::Before(id),
            (None, Some(id)) => Messages::From(id),
            (None, None) => Messages::Newest,
        };
        let mut snapshot = state
            .storage
            .get_thread_messages(&space_id, &thread_id, which)
            .map_err(|e| ApiError::storage(e, "Failed to load thread snapshot"))?;
        if !older {
            snapshot.context_summary =
                context_summary_for(&state, &space_id, &snapshot.thread.agent_id);
        }
        Ok(Json(snapshot))
    })
    .await
}

/// Deletes a chat and its folders on the host. The main chat and a chat with a running turn stay.
pub(super) async fn delete_thread_handler(
    State(state): State<AppState>,
    Path((space_id, thread_id)): Path<(SpaceId, ThreadId)>,
) -> Result<StatusCode, ApiError> {
    blocking(move || {
        state
            .storage
            .delete_thread(&space_id, &thread_id)
            .map_err(|e| ApiError::storage(e, "Failed to delete the chat"))?;
        for folder in [
            chat_folders::attachments(&state.data_dir, &thread_id),
            chat_folders::tool_images(&state.data_dir, &thread_id),
            state.data_dir.join("tmp").join(thread_id.as_str()),
        ] {
            if let Err(err) = std::fs::remove_dir_all(&folder)
                && err.kind() != std::io::ErrorKind::NotFound
            {
                warn!(%thread_id, error = %err, "a folder of a deleted chat stays");
            }
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

pub(super) async fn commands_handler(
    State(state): State<AppState>,
    Path(space_id): Path<SpaceId>,
    Extension(Principal(caller_id)): Extension<Principal>,
    Json(cmd): Json<CommandRequest>,
) -> Result<Response, ApiError> {
    let hash = payload_hash(&cmd);
    let (v, body_space_id, mismatch) = match &cmd {
        CommandRequest::Send { v, space_id, .. } => (
            *v,
            space_id,
            ("thread_not_found", "Space mismatch for command"),
        ),
        CommandRequest::Cancel { v, space_id, .. } => (
            *v,
            space_id,
            ("run_not_found", "Space mismatch for cancel command"),
        ),
    };
    if v != API_VERSION {
        return Err(ApiError::invalid(
            "unsupported_version",
            "Only API version 1 is supported",
        ));
    }
    if *body_space_id != space_id {
        return Err(ApiError::not_found(mismatch.0, mismatch.1));
    }

    match cmd {
        CommandRequest::Send {
            thread_id,
            request_id,
            text,
            ..
        } => {
            let sent = state
                .storage
                .send_or_queue(&space_id, &caller_id, &request_id, &thread_id, &text, &hash)
                .map_err(|e| ApiError::storage(e, "Failed to enqueue send command"))?;
            match sent {
                Sent::Started(sent) => {
                    let ack = sent.ack.clone();
                    state.turns.start(&space_id, &thread_id, text, sent);
                    Ok(Json(ack).into_response())
                }
                // The agent works: the message waits, and the end of the turn sends it.
                Sent::Queued { ack, event } => {
                    if let Some(event) = event {
                        state.storage.hub.publish(event);
                    }
                    Ok(Json(ack).into_response())
                }
            }
        }
        CommandRequest::Cancel {
            run_id, request_id, ..
        } => {
            let cancelled = state
                .storage
                .record_cancel(&space_id, &caller_id, &request_id, &run_id, &hash)
                .map_err(|e| ApiError::storage(e, "Failed to process cancel command"))?;
            if !cancelled.replayed {
                state.turns.runtime.cancel(&run_id).await;
            }
            Ok(Json(cancelled.ack).into_response())
        }
    }
}

/// Takes a queued message out of a chat and answers with it, so that a page can put its text back
/// in the composer.
pub(super) async fn remove_queued_handler(
    State(state): State<AppState>,
    Path((space_id, thread_id, id)): Path<(SpaceId, ThreadId, QueuedMessageId)>,
) -> ApiResult<QueuedMessage> {
    let removed = state
        .storage
        .remove_queued(&space_id, &thread_id, &id)
        .map_err(|_| ApiError::internal("Failed to remove the queued message"))?;
    let (removed, event) = removed.ok_or_else(|| {
        ApiError::not_found(
            "queued_message_not_found",
            "This message does not wait any more: it was sent or removed",
        )
    })?;
    state.storage.hub.publish(event);
    Ok(Json(removed))
}

#[derive(Deserialize)]
pub(super) struct SendQueueNow {
    /// One more message, which joins the others as the last.
    text: Option<String>,
}

/// Sends what waits in a chat now, as one message: the agent is stopped first if it works. The
/// body is optional.
pub(super) async fn send_queue_handler(
    State(state): State<AppState>,
    Path((space_id, thread_id)): Path<(SpaceId, ThreadId)>,
    body: axum::body::Bytes,
) -> Result<StatusCode, ApiError> {
    let more = match body.is_empty() {
        true => None,
        false => {
            serde_json::from_slice::<SendQueueNow>(&body)
                .map_err(|err| ApiError::invalid("invalid_request", err))?
                .text
        }
    };
    if let Some(text) = more {
        let event = state
            .storage
            .queue_message(&space_id, &thread_id, &text)
            .map_err(|e| ApiError::storage(e, "Failed to queue the message"))?;
        state.storage.hub.publish(event);
    }
    message_queue::send_now(&state.turns, &space_id, &thread_id).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Sends what happens in a space from now on. A client loads everything again when its stream opens.
/// The stream ends when its login ends, so a signed-out browser gets nothing more.
pub(super) async fn events_handler(
    State(state): State<AppState>,
    Path(space_id): Path<SpaceId>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let root: PathBuf = find_space(&state, &space_id)?.root_path.into();
    let rx = state.storage.hub.subscribe(&space_id);
    let storage = state.storage.clone();
    let id = space_id.clone();
    // The stream does not wait for the watch.
    let watch = move || {
        let mut folders: Vec<PathBuf> = storage.project_folders(&id).into_values().collect();
        folders.push(root.clone());
        FileWatch::start(folders)
    };
    let files = watch();

    let login = (state, headers);
    let events = stream::unfold((rx, files, login), move |(mut rx, mut files, login)| {
        let files_changed = EventEnvelope::change(&space_id, "files.changed");
        let watch = watch.clone();
        async move {
            let event = tokio::select! {
                // A client that fell behind has lost events, so its stream ends and it opens a new one.
                event = rx.recv() => event.ok()?,
                () = files.changed() => files_changed,
            };
            authenticate(&login.0, &login.1).ok()?;
            if event.kind == "projects.changed" {
                files = watch();
            }
            Some((Event::default().json_data(event), (rx, files, login)))
        }
    });
    let events = Sse::new(events).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keepalive"),
    );
    Ok(([("x-accel-buffering", "no")], events))
}
