use axum::Json;
use axum::extract::{Path, State};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::http::{ApiError, ApiResult, AppState};
use crate::oauth::StartOAuthRequest;
use crate::types::API_VERSION;

#[derive(Debug, Deserialize)]
pub struct SubmitOAuthCodeRequest {
    pub code: String,
}

pub async fn start_oauth_handler(
    State(state): State<AppState>,
    Json(req): Json<StartOAuthRequest>,
) -> ApiResult<Value> {
    let session = state
        .oauth
        .start(req, state.storage.clone(), state.secrets.clone())
        .await
        .map_err(|e| ApiError::fixable("oauth_start_failed", e))?;
    Ok(Json(json!({ "v": API_VERSION, "session": session })))
}

pub async fn oauth_status_handler(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    let session = state
        .oauth
        .status(&id)
        .await
        .ok_or_else(|| ApiError::not_found("not_found", "OAuth session not found"))?;
    Ok(Json(json!({ "v": API_VERSION, "session": session })))
}

/// Stops a sign-in: its login program and container go away.
pub async fn cancel_oauth_handler(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    let session = state
        .oauth
        .cancel(&id)
        .await
        .ok_or_else(|| ApiError::not_found("not_found", "OAuth session not found"))?;
    Ok(Json(json!({ "v": API_VERSION, "session": session })))
}

pub async fn submit_oauth_code_handler(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<SubmitOAuthCodeRequest>,
) -> ApiResult<Value> {
    let session = state
        .oauth
        .submit_code(&id, &req.code)
        .await
        .map_err(|e| ApiError::fixable("oauth_code_failed", e))?;
    Ok(Json(json!({ "v": API_VERSION, "session": session })))
}
