use axum::Json;
use axum::extract::{Path as AxumPath, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;

use crate::http::{AppState, authenticate, error_response};
use crate::oauth::StartOAuthRequest;
use crate::types::{API_VERSION, ApiErrorEnvelope, RetryPolicy};

#[derive(Debug, Deserialize)]
pub struct SubmitOAuthCodeRequest {
    pub code: String,
}

pub async fn start_oauth_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    uri: Uri,
    Json(req): Json<StartOAuthRequest>,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    match state
        .oauth
        .start(req, state.storage.clone(), state.secrets.clone())
        .await
    {
        Ok(session) => (
            StatusCode::OK,
            Json(serde_json::json!({ "v": API_VERSION, "session": session })),
        )
            .into_response(),
        Err(e) => error_response(
            StatusCode::BAD_REQUEST,
            ApiErrorEnvelope::new(
                "oauth_start_failed",
                e.to_string(),
                RetryPolicy::AfterChange,
            ),
        ),
    }
}

pub async fn oauth_status_handler(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }
    match state.oauth.status(&id).await {
        Some(session) => (
            StatusCode::OK,
            Json(serde_json::json!({ "v": API_VERSION, "session": session })),
        )
            .into_response(),
        None => error_response(
            StatusCode::NOT_FOUND,
            ApiErrorEnvelope::new("not_found", "OAuth session not found", RetryPolicy::Never),
        ),
    }
}

pub async fn submit_oauth_code_handler(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
    Json(req): Json<SubmitOAuthCodeRequest>,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    match state.oauth.submit_code(&id, &req.code).await {
        Ok(session) => (
            StatusCode::OK,
            Json(serde_json::json!({ "v": API_VERSION, "session": session })),
        )
            .into_response(),
        Err(e) => error_response(
            StatusCode::BAD_REQUEST,
            ApiErrorEnvelope::new("oauth_code_failed", e.to_string(), RetryPolicy::AfterChange),
        ),
    }
}
