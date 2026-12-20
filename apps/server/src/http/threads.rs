use std::time::Duration;

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use futures_util::stream;

use crate::http::context::context_summary_for;
use crate::http::helpers::find_space;
use crate::http::security::Principal;
use crate::http::{ApiError, ApiResult, AppState};
use crate::storage::payload_hash;
use crate::types::{
    API_VERSION, CommandRequest, SpaceId, SpacesResponse, ThreadId, ThreadSnapshot,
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

pub(super) async fn get_thread_snapshot_handler(
    State(state): State<AppState>,
    Path((space_id, thread_id)): Path<(SpaceId, ThreadId)>,
) -> ApiResult<ThreadSnapshot> {
    let mut snapshot = state
        .storage
        .get_thread_snapshot(&space_id, &thread_id)
        .map_err(|e| ApiError::storage(e, "Failed to load thread snapshot"))?;
    snapshot.context_summary = context_summary_for(&state, &space_id, &snapshot.thread.agent_id);
    Ok(Json(snapshot))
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
                .enqueue_send(&space_id, &caller_id, &request_id, &thread_id, &text, &hash)
                .map_err(|e| ApiError::storage(e, "Failed to enqueue send command"))?;
            let ack = sent.ack.clone();
            state.turns.start(&space_id, &thread_id, text, sent);
            Ok(Json(ack).into_response())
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

/// Sends what happens in a space from now on. A client loads everything again when its stream opens.
pub(super) async fn events_handler(
    State(state): State<AppState>,
    Path(space_id): Path<SpaceId>,
) -> Result<impl IntoResponse, ApiError> {
    find_space(&state, &space_id)?;

    let events = stream::unfold(
        state.storage.hub.subscribe(&space_id),
        |mut rx| async move {
            // A client that fell behind has lost events, so its stream ends and it opens a new one.
            let event = rx.recv().await.ok()?;
            Some((Event::default().json_data(event), rx))
        },
    );
    let events = Sse::new(events).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keepalive"),
    );
    Ok(([("x-accel-buffering", "no")], events))
}
