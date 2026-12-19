use std::convert::Infallible;
use std::time::Duration;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use futures_util::stream::{self, StreamExt};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::broadcast::error::RecvError;

use crate::http::{AppState, authenticate, error_response};
use crate::runtime::TurnRequest;
use crate::spaces::spawn_runtime_turn;
use crate::storage::{EventsReplay, StorageError, payload_hash};
use crate::types::{
    API_VERSION, ApiErrorEnvelope, CommandRequest, EventEnvelope, RetryPolicy, SpacesResponse,
};

#[derive(Debug, Deserialize)]
pub struct EventsQuery {
    pub after: Option<i64>,
}

pub(crate) async fn list_spaces_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }

    match state.storage.list_spaces() {
        Ok(spaces) => (
            StatusCode::OK,
            Json(SpacesResponse {
                v: API_VERSION,
                spaces,
            }),
        )
            .into_response(),
        Err(_) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("internal_error", "Failed to list spaces", RetryPolicy::Safe),
        ),
    }
}

pub(crate) async fn get_thread_snapshot_handler(
    State(state): State<AppState>,
    Path((space_id, thread_id)): Path<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }

    match state.storage.get_thread_snapshot(&space_id, &thread_id) {
        Ok(mut snapshot) => {
            snapshot.context_summary = crate::http::context::context_summary_for(
                &state,
                &space_id,
                &snapshot.thread.agent_id,
            );
            (StatusCode::OK, Json(snapshot)).into_response()
        }
        Err(StorageError::ThreadNotFound) => error_response(
            StatusCode::NOT_FOUND,
            ApiErrorEnvelope::new(
                "thread_not_found",
                "Thread not found in this space",
                RetryPolicy::Never,
            ),
        ),
        Err(_) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new(
                "internal_error",
                "Failed to load thread snapshot",
                RetryPolicy::Safe,
            ),
        ),
    }
}

pub(crate) async fn commands_handler(
    State(state): State<AppState>,
    Path(space_id): Path<String>,
    headers: HeaderMap,
    uri: Uri,
    Json(cmd): Json<CommandRequest>,
) -> Response {
    let caller_id = match authenticate(&state, &headers, &uri, true).await {
        Ok(principal) => principal,
        Err(resp) => return resp,
    };
    let hash = payload_hash(&cmd);

    match cmd {
        CommandRequest::Send {
            v,
            space_id: body_space_id,
            thread_id,
            request_id,
            text,
        } => {
            handle_send_command(
                &state,
                &space_id,
                &caller_id,
                v,
                &body_space_id,
                thread_id,
                &request_id,
                text,
                &hash,
            )
            .await
        }
        CommandRequest::Cancel {
            v,
            space_id: body_space_id,
            run_id,
            request_id,
        } => {
            handle_cancel_command(
                &state,
                &space_id,
                &caller_id,
                v,
                &body_space_id,
                &run_id,
                &request_id,
                &hash,
            )
            .await
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_send_command(
    state: &AppState,
    space_id: &str,
    caller_id: &str,
    v: u32,
    body_space_id: &str,
    thread_id: String,
    request_id: &str,
    text: String,
    hash: &str,
) -> Response {
    if v != API_VERSION {
        return error_response(
            StatusCode::BAD_REQUEST,
            ApiErrorEnvelope::new(
                "unsupported_version",
                "Only API version 1 is supported",
                RetryPolicy::Never,
            ),
        );
    }
    if body_space_id != space_id {
        return error_response(
            StatusCode::NOT_FOUND,
            ApiErrorEnvelope::new(
                "thread_not_found",
                "Space mismatch for command",
                RetryPolicy::Never,
            ),
        );
    }

    match state
        .storage
        .enqueue_send(space_id, caller_id, request_id, &thread_id, &text, hash)
    {
        Ok(res) => {
            let ack = res.ack.clone();
            if !res.replayed {
                state.hub.publish_many(&res.events).await;
                if let Err(resp) = spawn_coordinated_send(state, space_id, thread_id, text, res) {
                    return resp;
                }
            }
            (StatusCode::OK, Json(ack)).into_response()
        }
        Err(StorageError::ThreadNotFound) => error_response(
            StatusCode::NOT_FOUND,
            ApiErrorEnvelope::new(
                "thread_not_found",
                "Thread not found in this space",
                RetryPolicy::Never,
            ),
        ),
        Err(StorageError::RequestConflict) => error_response(
            StatusCode::CONFLICT,
            ApiErrorEnvelope::new(
                "request_conflict",
                "request_id was already used with a different payload",
                RetryPolicy::Never,
            ),
        ),
        Err(StorageError::RunActive { run_id }) => error_response(
            StatusCode::CONFLICT,
            ApiErrorEnvelope::new(
                "run_active",
                "A run is already active on this thread",
                RetryPolicy::AfterChange,
            )
            .with_run_id(run_id),
        ),
        Err(_) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new(
                "internal_error",
                "Failed to enqueue send command",
                RetryPolicy::Safe,
            ),
        ),
    }
}

fn spawn_coordinated_send(
    state: &AppState,
    space_id: &str,
    thread_id: String,
    text: String,
    res: crate::storage::EnqueueSendResult,
) -> std::result::Result<(), Response> {
    match crate::git::prepare_turn_checkout(
        &state.storage,
        space_id,
        "chat",
        &res.ack.run_id,
        &res.ack.run_id,
        &res.project_dir,
        &thread_id,
        &res.agent_id,
        &text,
        res.native_session_id.as_deref(),
        &res.readonly_dir,
    ) {
        Ok(prepared) if !prepared.deferred => {
            spawn_runtime_turn(
                state.storage.clone(),
                state.hub.clone(),
                state.runtime.clone(),
                TurnRequest {
                    space_id: space_id.to_string(),
                    agent_id: res.agent_id,
                    thread_id,
                    run_id: res.ack.run_id,
                    text,
                    native_session_id: res.native_session_id,
                    project_dir: prepared.project_dir,
                    readonly_dir: res.readonly_dir,
                    ..Default::default()
                },
            );
            Ok(())
        }
        Ok(_) => Ok(()),
        Err(_) => Err(error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new(
                "internal_error",
                "Failed to coordinate Git checkout for send",
                RetryPolicy::Safe,
            ),
        )),
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_cancel_command(
    state: &AppState,
    space_id: &str,
    caller_id: &str,
    v: u32,
    body_space_id: &str,
    run_id: &str,
    request_id: &str,
    hash: &str,
) -> Response {
    if v != API_VERSION {
        return error_response(
            StatusCode::BAD_REQUEST,
            ApiErrorEnvelope::new(
                "unsupported_version",
                "Only API version 1 is supported",
                RetryPolicy::Never,
            ),
        );
    }
    if body_space_id != space_id {
        return error_response(
            StatusCode::NOT_FOUND,
            ApiErrorEnvelope::new(
                "run_not_found",
                "Space mismatch for cancel command",
                RetryPolicy::Never,
            ),
        );
    }

    match state
        .storage
        .record_cancel(space_id, caller_id, request_id, run_id, hash)
    {
        Ok(res) => {
            if !res.replayed {
                state.runtime.cancel(run_id).await;
                crate::git::drop_deferred_run(&state.storage, run_id);
            }
            (StatusCode::OK, Json(res.ack)).into_response()
        }
        Err(StorageError::RunNotFound) => error_response(
            StatusCode::NOT_FOUND,
            ApiErrorEnvelope::new(
                "run_not_found",
                "Run not found in this space",
                RetryPolicy::Never,
            ),
        ),
        Err(StorageError::RequestConflict) => error_response(
            StatusCode::CONFLICT,
            ApiErrorEnvelope::new(
                "request_conflict",
                "request_id was already used with a different payload",
                RetryPolicy::Never,
            ),
        ),
        Err(_) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new(
                "internal_error",
                "Failed to process cancel command",
                RetryPolicy::Safe,
            ),
        ),
    }
}

pub(crate) async fn events_handler(
    State(state): State<AppState>,
    Path(space_id): Path<String>,
    Query(query): Query<EventsQuery>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }

    match state.storage.get_space(&space_id) {
        Ok(Some(_)) => {}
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
    }

    let last_event_id = headers
        .get("last-event-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<i64>().ok());
    let after_cursor = last_event_id.or(query.after).unwrap_or(0);

    let rx = state.hub.subscribe(&space_id).await;
    let initial = match state.storage.get_events_after(&space_id, after_cursor) {
        Ok(replay) => replay,
        Err(_) => {
            return error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorEnvelope::new(
                    "internal_error",
                    "Failed to replay events",
                    RetryPolicy::Safe,
                ),
            );
        }
    };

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
                thread_id: String::new(),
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
                            thread_id: String::new(),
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

    let mut resp = Sse::new(initial_stream.chain(live_stream))
        .keep_alive(
            KeepAlive::new()
                .interval(Duration::from_secs(15))
                .text("keepalive"),
        )
        .into_response();
    resp.headers_mut().insert(
        header::HeaderName::from_static("x-accel-buffering"),
        HeaderValue::from_static("no"),
    );
    resp
}

fn to_sse_event(ev: &EventEnvelope) -> Event {
    let data = serde_json::to_string(ev).unwrap_or_else(|_| "{}".to_string());
    Event::default().id(ev.cursor.to_string()).data(data)
}
