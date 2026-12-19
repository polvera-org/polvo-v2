pub mod phase2;
pub mod phase4;

use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use futures_util::stream::{self, StreamExt};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::broadcast::error::RecvError;

use crate::auth::{AuthService, generate_session_token, sha256_hex};
use crate::broker::{CredentialBroker, SecretStore};
use crate::events::EventHub;
use crate::runtime::{Runtime, TurnRequest};
use crate::spaces::spawn_runtime_turn;
use crate::storage::{EventsReplay, Storage, StorageError, payload_hash};
use crate::wiki::WikiIndexManager;
use crate::types::{
    API_VERSION, ApiErrorEnvelope, CommandRequest, EventEnvelope, HealthPrerequisites,
    HealthResponse, PRINCIPAL_OWNER, PairRequest, PairResponse, PrereqStatus, Prerequisite,
    RetryPolicy, SpacesResponse,
};

#[cfg(not(debug_assertions))]
#[derive(rust_embed::RustEmbed)]
#[folder = "../web/dist"]
struct WebAssets;

#[derive(Clone)]
pub struct AppState {
    pub storage: Storage,
    pub auth: AuthService,
    pub hub: EventHub,
    pub runtime: Arc<dyn Runtime>,
    pub wiki_index: WikiIndexManager,
    pub secrets: SecretStore,
    pub broker: Option<CredentialBroker>,
    pub data_dir_writable: bool,
    pub runtime_mode: String,
    pub web_dist_dir: PathBuf,
}

#[derive(Debug, Deserialize)]
pub struct EventsQuery {
    pub after: Option<i64>,
}

pub fn build_router(state: AppState) -> Router {
    let api_router = Router::new()
        .route("/api/v1/auth/pair", post(pair_handler))
        .route("/api/v1/health", get(health_handler))
        .route(
            "/api/v1/spaces",
            get(list_spaces_handler).post(phase2::create_or_open_space_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}",
            get(phase2::get_space_detail_handler).patch(phase2::update_space_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/threads",
            post(phase2::create_thread_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/threads/{thread_id}",
            get(get_thread_snapshot_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/agents",
            post(phase2::create_agent_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/agents/{agent_id}",
            patch(phase2::update_agent_handler).delete(phase2::delete_agent_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/projects",
            post(phase2::attach_project_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/projects/{project_id}",
            delete(phase2::detach_project_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/history",
            get(phase2::space_history_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/projects/{project_id}/history",
            get(phase2::project_history_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/files",
            get(phase2::list_files_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/file",
            get(phase2::read_file_handler)
                .put(phase2::save_file_handler)
                .post(phase2::create_file_handler)
                .delete(phase2::delete_file_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/wiki/search",
            get(phase2::wiki_search_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/wiki/links",
            get(phase2::wiki_links_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/wiki/reindex",
            post(phase2::wiki_reindex_handler),
        )
        .route(
            "/api/v1/credentials/providers",
            get(phase4::list_provider_accounts_handler)
                .post(phase4::upsert_provider_account_handler),
        )
        .route(
            "/api/v1/credentials/providers/{id}",
            delete(phase4::delete_provider_account_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/credentials/services",
            get(phase4::list_service_credentials_handler)
                .post(phase4::upsert_service_credential_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/credentials/services/{id}",
            delete(phase4::delete_service_credential_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/git-auth",
            get(phase4::get_space_git_auth_handler)
                .put(phase4::upsert_space_git_auth_handler)
                .delete(phase4::delete_space_git_auth_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/usage",
            get(phase4::get_space_usage_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/commands",
            post(commands_handler),
        )
        .route("/api/v1/spaces/{space_id}/events", get(events_handler))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            api_security_middleware,
        ));

    api_router
        .fallback(static_fallback_handler)
        .with_state(state)
}

async fn api_security_middleware(
    State(state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    if let Err(resp) = check_host(&state.auth, req.headers()) {
        return resp;
    }
    let is_sse = req.uri().path().ends_with("/events");
    let enforce_origin = req.method() != Method::GET && req.method() != Method::HEAD || is_sse;
    if enforce_origin && let Err(resp) = check_origin(&state.auth, req.headers()) {
        return resp;
    }
    if let Err(resp) = check_no_query_creds(req.uri()) {
        return resp;
    }
    next.run(req).await
}

pub(crate) fn error_response(status: StatusCode, envelope: ApiErrorEnvelope) -> Response {
    (status, Json(envelope)).into_response()
}

fn check_host(auth: &AuthService, headers: &HeaderMap) -> Result<(), Response> {
    if !auth.is_allowed_host(headers) {
        return Err(error_response(
            StatusCode::FORBIDDEN,
            ApiErrorEnvelope::new(
                "forbidden_origin",
                "Host header is not an allowed loopback address",
                RetryPolicy::Never,
            ),
        ));
    }
    Ok(())
}

fn check_origin(auth: &AuthService, headers: &HeaderMap) -> Result<(), Response> {
    if !auth.is_allowed_origin(headers) {
        return Err(error_response(
            StatusCode::FORBIDDEN,
            ApiErrorEnvelope::new(
                "forbidden_origin",
                "Origin header is not allowed",
                RetryPolicy::Never,
            ),
        ));
    }
    Ok(())
}

fn check_no_query_creds(uri: &Uri) -> Result<(), Response> {
    if AuthService::has_query_credentials(uri.query()) {
        return Err(error_response(
            StatusCode::UNAUTHORIZED,
            ApiErrorEnvelope::new(
                "unauthorized",
                "Credentials are not allowed in query parameters",
                RetryPolicy::Never,
            ),
        ));
    }
    Ok(())
}

pub(crate) async fn authenticate(
    state: &AppState,
    headers: &HeaderMap,
    uri: &Uri,
    enforce_origin: bool,
) -> Result<String, Response> {
    check_host(&state.auth, headers)?;
    if enforce_origin {
        check_origin(&state.auth, headers)?;
    }
    check_no_query_creds(uri)?;

    if let Some(bearer) = AuthService::extract_bearer(headers) {
        if state.auth.verify_bearer(bearer) {
            return Ok(PRINCIPAL_OWNER.to_string());
        }
        return Err(error_response(
            StatusCode::UNAUTHORIZED,
            ApiErrorEnvelope::new(
                "unauthorized",
                "Invalid bearer credential",
                RetryPolicy::AfterChange,
            ),
        ));
    }

    if let Some(cookie_token) = AuthService::extract_session_cookie(headers) {
        let token_hash = sha256_hex(&cookie_token);
        match state.storage.lookup_auth_session(&token_hash) {
            Ok(Some(principal)) => return Ok(principal),
            Ok(None) => {}
            Err(_) => {
                return Err(error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ApiErrorEnvelope::new(
                        "internal_error",
                        "Failed to validate session",
                        RetryPolicy::Safe,
                    ),
                ));
            }
        }
    }

    Err(error_response(
        StatusCode::UNAUTHORIZED,
        ApiErrorEnvelope::new(
            "unauthorized",
            "Authentication required",
            RetryPolicy::AfterChange,
        )
        .with_repair("Pair this browser via POST /api/v1/auth/pair or supply a bearer key."),
    ))
}

async fn pair_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    uri: Uri,
    Json(req): Json<PairRequest>,
) -> Response {
    if let Err(resp) = check_host(&state.auth, &headers) {
        return resp;
    }
    if let Err(resp) = check_origin(&state.auth, &headers) {
        return resp;
    }
    if let Err(resp) = check_no_query_creds(&uri) {
        return resp;
    }

    if !state.auth.consume_pairing_code(&req.code).await {
        return error_response(
            StatusCode::UNAUTHORIZED,
            ApiErrorEnvelope::new(
                "unauthorized",
                "Pairing code is invalid, expired, or already used",
                RetryPolicy::AfterChange,
            ),
        );
    }

    let raw_token = generate_session_token();
    let token_hash = sha256_hex(&raw_token);
    if state
        .storage
        .create_auth_session(&token_hash, PRINCIPAL_OWNER)
        .is_err()
    {
        return error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new(
                "internal_error",
                "Failed to persist session",
                RetryPolicy::Safe,
            ),
        );
    }

    let body = PairResponse {
        v: API_VERSION,
        authenticated: true,
        principal: PRINCIPAL_OWNER.to_string(),
    };
    let mut resp = (StatusCode::OK, Json(body)).into_response();
    if let Ok(cookie_val) = HeaderValue::from_str(&AuthService::session_cookie_header(&raw_token)) {
        resp.headers_mut().insert(header::SET_COOKIE, cookie_val);
    }
    resp
}

async fn health_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }

    let data_dir = if state.data_dir_writable {
        Prerequisite {
            status: PrereqStatus::Ok,
            hint: "Data directory is writable".to_string(),
        }
    } else {
        Prerequisite {
            status: PrereqStatus::Error,
            hint: "Data directory is not writable".to_string(),
        }
    };

    let (docker, template, crabd, provider_key) = probe_runtime_prerequisites(&state.runtime_mode);

    let resp = HealthResponse {
        v: API_VERSION,
        version: env!("CARGO_PKG_VERSION").to_string(),
        prerequisites: HealthPrerequisites {
            docker,
            template,
            crabd,
            provider_key,
            data_dir,
        },
    };
    (StatusCode::OK, Json(resp)).into_response()
}

fn probe_runtime_prerequisites(
    runtime_mode: &str,
) -> (Prerequisite, Prerequisite, Prerequisite, Prerequisite) {
    let has_provider_key = std::env::var("SUBQ_API_KEY")
        .ok()
        .is_some_and(|v| !v.trim().is_empty())
        || std::env::var("ANTHROPIC_API_KEY")
            .ok()
            .is_some_and(|v| !v.trim().is_empty())
        || std::env::var("OPENAI_API_KEY")
            .ok()
            .is_some_and(|v| !v.trim().is_empty())
        || std::env::var("OPENROUTER_API_KEY")
            .ok()
            .is_some_and(|v| !v.trim().is_empty());

    let provider_key = if has_provider_key {
        Prerequisite {
            status: PrereqStatus::Ok,
            hint: "A provider API key is configured in the environment".to_string(),
        }
    } else if runtime_mode == "scripted" {
        Prerequisite {
            status: PrereqStatus::Missing,
            hint: "Not required for scripted runtime; set a provider key for live runs".to_string(),
        }
    } else {
        Prerequisite {
            status: PrereqStatus::Missing,
            hint: "Set SUBQ_API_KEY (or another supported provider API key env var)".to_string(),
        }
    };

    let docker_ok = command_succeeds("docker", &["info"]);
    let docker = if docker_ok {
        Prerequisite {
            status: PrereqStatus::Ok,
            hint: "Docker daemon is reachable".to_string(),
        }
    } else {
        Prerequisite {
            status: PrereqStatus::Missing,
            hint: "Docker daemon not reachable; required for Docker sandbox backend".to_string(),
        }
    };

    let template_ok = docker_ok
        && command_succeeds(
            "docker",
            &[
                "image",
                "inspect",
                &format!("sandcrab/{}:0.1.0", crate::runtime::live::DEFAULT_TEMPLATE),
            ],
        );
    let template = if template_ok {
        Prerequisite {
            status: PrereqStatus::Ok,
            hint: format!(
                "Template image sandcrab/{}:0.1.0 is available",
                crate::runtime::live::DEFAULT_TEMPLATE
            ),
        }
    } else {
        Prerequisite {
            status: PrereqStatus::Missing,
            hint: format!(
                "Template image sandcrab/{}:0.1.0 not found locally",
                crate::runtime::live::DEFAULT_TEMPLATE
            ),
        }
    };

    let crabd = match crate::runtime::live::detect_crabd_path() {
        Some(_) => Prerequisite {
            status: PrereqStatus::Ok,
            hint: "crabd binary is installed and readable".to_string(),
        },
        None => Prerequisite {
            status: PrereqStatus::Missing,
            hint: "crabd not found; set SANDCRAB_CRABD or install ~/.sandcrab/dist/current/crabd"
                .to_string(),
        },
    };

    (docker, template, crabd, provider_key)
}

fn command_succeeds(program: &str, args: &[&str]) -> bool {
    std::process::Command::new(program)
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

async fn list_spaces_handler(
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

async fn get_thread_snapshot_handler(
    State(state): State<AppState>,
    Path((space_id, thread_id)): Path<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }

    match state.storage.get_thread_snapshot(&space_id, &thread_id) {
        Ok(snapshot) => (StatusCode::OK, Json(snapshot)).into_response(),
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

async fn commands_handler(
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

            match state.storage.enqueue_send(
                &space_id,
                &caller_id,
                &request_id,
                &thread_id,
                &text,
                &hash,
            ) {
                Ok(res) => {
                    if !res.replayed {
                        // Publish committed events after commit.
                        state.hub.publish_many(&res.events).await;
                        // Launch runtime execution asynchronously.
                        let turn_req = TurnRequest {
                            space_id: space_id.clone(),
                            agent_id: res.agent_id,
                            thread_id,
                            run_id: res.ack.run_id.clone(),
                            text,
                            native_session_id: res.native_session_id,
                            project_dir: res.project_dir,
                            readonly_dir: res.readonly_dir,
                        };
                        spawn_runtime_turn(
                            state.storage.clone(),
                            state.hub.clone(),
                            state.runtime.clone(),
                            turn_req,
                        );
                    }
                    (StatusCode::OK, Json(res.ack)).into_response()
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
        CommandRequest::Cancel {
            v,
            space_id: body_space_id,
            run_id,
            request_id,
        } => {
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
                .record_cancel(&space_id, &caller_id, &request_id, &run_id, &hash)
            {
                Ok(res) => {
                    if !res.replayed {
                        state.runtime.cancel(&run_id).await;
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
    }
}

async fn events_handler(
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

    // Subscribe BEFORE replaying so no event committed between replay and subscribe is lost.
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

    let (initial_events, last_sent_cursor): (Vec<EventEnvelope>, i64) = match initial {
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
                data: json!({
                    "reason": reason,
                    "current_cursor": current_cursor
                }),
            };
            (vec![reset], current_cursor)
        }
    };

    let initial_stream = stream::iter(
        initial_events
            .into_iter()
            .map(|ev| Ok::<_, Infallible>(to_sse_event(&ev))),
    );

    let live_space_id = space_id.clone();
    let live_stream = stream::unfold(
        (rx, last_sent_cursor, live_space_id),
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
                            data: json!({
                                "reason": "lagged",
                                "current_cursor": last_cursor
                            }),
                        };
                        return Some((Ok(to_sse_event(&reset)), (rx, last_cursor, space_id)));
                    }
                    Err(RecvError::Closed) => return None,
                }
            }
        },
    );

    let merged = initial_stream.chain(live_stream);
    let mut resp = Sse::new(merged)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)).text("keepalive"))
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

async fn static_fallback_handler(State(state): State<AppState>, uri: Uri) -> Response {
    let path = uri.path();
    if path.starts_with("/api/") || path == "/api" {
        return error_response(
            StatusCode::NOT_FOUND,
            ApiErrorEnvelope::new("not_found", "API route not found", RetryPolicy::Never),
        );
    }

    let trimmed = path.trim_start_matches('/');
    serve_static_asset(&state, trimmed)
}

#[cfg(not(debug_assertions))]
fn serve_static_asset(_state: &AppState, path: &str) -> Response {
    let candidate = if path.is_empty() { "index.html" } else { path };
    let file = WebAssets::get(candidate).or_else(|| WebAssets::get("index.html"));
    match file {
        Some(content) => {
            let resolved_name = if WebAssets::get(candidate).is_some() {
                candidate
            } else {
                "index.html"
            };
            let mime = mime_guess::from_path(resolved_name).first_or_octet_stream();
            (
                StatusCode::OK,
                [(header::CONTENT_TYPE, mime.as_ref().to_string())],
                content.data.into_owned(),
            )
                .into_response()
        }
        None => (StatusCode::NOT_FOUND, "index.html not embedded").into_response(),
    }
}

#[cfg(debug_assertions)]
fn serve_static_asset(state: &AppState, path: &str) -> Response {
    let candidate = if path.is_empty() { "index.html" } else { path };
    // Prevent path traversal.
    if candidate.contains("..") {
        return (StatusCode::BAD_REQUEST, "invalid path").into_response();
    }
    let full = state.web_dist_dir.join(candidate);
    let target = if full.is_file() {
        full
    } else {
        state.web_dist_dir.join("index.html")
    };
    match std::fs::read(&target) {
        Ok(bytes) => {
            let mime = mime_guess::from_path(&target).first_or_octet_stream();
            (
                StatusCode::OK,
                [(header::CONTENT_TYPE, mime.as_ref().to_string())],
                bytes,
            )
                .into_response()
        }
        Err(_) => (
            StatusCode::NOT_FOUND,
            "Web assets not found. Run `npm run build` or use Vite dev server.",
        )
            .into_response(),
    }
}
