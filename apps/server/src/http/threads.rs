use std::convert::Infallible;
use std::time::Duration;

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use futures_util::stream::{self, StreamExt};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::broadcast::error::RecvError;

use crate::http::context::context_summary_for;
use crate::http::helpers::find_space;
use crate::http::security::Principal;
use crate::http::{ApiError, ApiResult, AppState};
use crate::storage::{EventsReplay, payload_hash};
use crate::types::{
    API_VERSION, CommandRequest, EventEnvelope, SpaceId, SpacesResponse, ThreadId, ThreadSnapshot,
};

#[derive(Debug, Deserialize)]
pub struct EventsQuery {
    pub after: Option<i64>,
}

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

pub(super) async fn events_handler(
    State(state): State<AppState>,
    Path(space_id): Path<SpaceId>,
    Query(query): Query<EventsQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    find_space(&state, &space_id)?;

    let last_event_id = headers
        .get("last-event-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<i64>().ok());
    let after_cursor = last_event_id.or(query.after).unwrap_or(0);

    let rx = state.storage.hub.subscribe(&space_id);
    let initial = state
        .storage
        .get_events_after(&space_id, after_cursor)
        .map_err(|_| ApiError::internal("Failed to replay events"))?;

    let (initial_events, last_sent_cursor) = match initial {
        EventsReplay::Events(evts) => {
            let max_c = evts.last().map(|e| e.cursor).unwrap_or(after_cursor);
            (evts, max_c)
        }
        EventsReplay::Reset {
            reason,
            current_cursor,
        } => {
            let reset = EventEnvelope {
                v: API_VERSION,
                space_id: space_id.clone(),
                cursor: current_cursor,
                thread_id: ThreadId::default(),
                run_id: None,
                kind: "stream.reset".to_string(),
                data: json!({ "reason": reason, "current_cursor": current_cursor }),
            };
            (vec![reset], current_cursor)
        }
    };

    let initial_stream = stream::iter(
        initial_events
            .into_iter()
            .map(|ev| Ok::<_, Infallible>(to_sse_event(&ev))),
    );

    let live_stream = stream::unfold(
        (rx, last_sent_cursor, space_id),
        |(mut rx, mut last_cursor, space_id)| async move {
            loop {
                match rx.recv().await {
                    Ok(ev) => {
                        if ev.cursor <= last_cursor {
                            continue;
                        }
                        last_cursor = ev.cursor;
                        return Some((Ok(to_sse_event(&ev)), (rx, last_cursor, space_id)));
                    }
                    Err(RecvError::Lagged(_)) => {
                        let reset = EventEnvelope {
                            v: API_VERSION,
                            space_id: space_id.clone(),
                            cursor: last_cursor,
                            thread_id: ThreadId::default(),
                            run_id: None,
                            kind: "stream.reset".to_string(),
                            data: json!({ "reason": "lagged", "current_cursor": last_cursor }),
                        };
                        return Some((Ok(to_sse_event(&reset)), (rx, last_cursor, space_id)));
                    }
                    Err(RecvError::Closed) => return None,
                }
            }
        },
    );

    let events = Sse::new(initial_stream.chain(live_stream)).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keepalive"),
    );
    Ok(([("x-accel-buffering", "no")], events))
}

fn to_sse_event(ev: &EventEnvelope) -> Event {
    let data = serde_json::to_string(ev).unwrap_or_else(|_| "{}".to_string());
    Event::default().id(ev.cursor.to_string()).data(data)
}
