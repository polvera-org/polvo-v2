//! The owner makes codes, and sees and removes arms. A computer joins with a code, and connects with
//! the token it got for it.

use axum::Json;
use axum::extract::{Path, State, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use chrono::{Duration, SecondsFormat, Utc};

use crate::arms::{
    CODE_MINUTES, CodeRefusal, Goodbye, MAX_CHUNK, NEEDS_UPDATE, STREAM_HEADER, VERSION,
    VERSION_HEADER, WORKBENCHES_HEADER,
};
use crate::auth::{AuthService, generate_token, sha256_hex};
use crate::http::security::accepted;
use crate::http::{ApiError, ApiResult, AppState};
use crate::types::{
    API_VERSION, ArmCodeResponse, ArmId, ArmName, ArmsResponse, JoinRequest, JoinResponse,
    RetryPolicy,
};

/// The longest body of a join: a code and a name of 80 characters, each written as `\u` escapes.
pub(super) const MAX_JOIN_BYTES: usize = 1024;
/// An arm sends only pings. A frame has the same limit: room for a whole one is made when it starts.
const MAX_MESSAGE_BYTES: usize = 1024;

pub(super) async fn make_code_handler(State(state): State<AppState>) -> ApiResult<ArmCodeResponse> {
    let expires_at = Utc::now() + Duration::minutes(CODE_MINUTES.into());
    Ok(Json(ArmCodeResponse {
        v: API_VERSION,
        code: state.join_codes.make(),
        expires_at: expires_at.to_rfc3339_opts(SecondsFormat::Millis, true),
    }))
}

pub(super) async fn list_arms_handler(State(state): State<AppState>) -> ApiResult<ArmsResponse> {
    Ok(Json(ArmsResponse {
        v: API_VERSION,
        arms: state.arms.list().map_err(ApiError::internal)?,
        public_url: state.auth.public_origin(),
    }))
}

pub(super) async fn remove_arm_handler(
    State(state): State<AppState>,
    Path(id): Path<ArmId>,
) -> Result<StatusCode, ApiError> {
    if !state.storage.delete_arm(&id).map_err(ApiError::internal)? {
        return Err(ApiError::not_found("arm_not_found", "There is no such arm"));
    }
    state.arms.end(&id, Goodbye::Removed);
    state.arms.changed();
    Ok(StatusCode::NO_CONTENT)
}

/// Trades a code for the arm's token. A code that is refused counts as a wrong try, also a used or
/// an expired one: who has an old code must not be able to end the wait after wrong passwords.
/// A computer that shows the token of an arm is that arm, and replaces it.
pub(super) async fn join_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<JoinRequest>,
) -> ApiResult<JoinResponse> {
    let name = ArmName::try_from(req.name).map_err(|why| ApiError::fixable("invalid_name", why))?;
    let old = arm_of(&state, &headers)?;
    let token = generate_token();
    let token_hash = sha256_hex(&token);
    let (codes, storage, arms) = (state.join_codes, state.storage, state.arms);
    let attempt = state
        .auth
        .attempt(move || {
            codes.trade(&req.code, || {
                storage.add_arm(&name, &token_hash, old.as_ref())?;
                // Here, because this runs to its end also when the request is cut.
                if let Some(old) = &old {
                    arms.end(old, Goodbye::Replaced);
                }
                arms.changed();
                Ok(())
            })
        })
        .await;
    accepted(attempt, |refusal| match refusal {
        CodeRefusal::Unknown => (
            "arm_code_wrong",
            "The hub does not know this code. Check it, or make a new one on the hub.",
        ),
        CodeRefusal::Used => (
            "arm_code_used",
            "This code was used already. A code joins one computer: make a new one on the hub.",
        ),
        CodeRefusal::Expired => (
            "arm_code_expired",
            "This code has expired. Make a new one on the hub and use it within ten minutes.",
        ),
    })?;
    Ok(Json(JoinResponse {
        v: API_VERSION,
        token,
    }))
}

/// Takes the connection of an arm and keeps it. Without the token of an arm, or with another
/// version than the hub's, nothing stays open.
pub(super) async fn connect_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Result<Response, ApiError> {
    let arm = arm_of(&state, &headers)?.ok_or_else(|| {
        ApiError::new(
            StatusCode::UNAUTHORIZED,
            "arm_unknown",
            "The hub does not know this arm. If it was removed, join again with a new code from the hub.",
            RetryPolicy::AfterChange,
        )
    })?;
    let version = headers.get(VERSION_HEADER);
    // An empty or over-long one is no version: the hub keeps it and the page shows it.
    let version = version
        .and_then(|version| version.to_str().ok())
        .filter(|version| !version.is_empty() && version.len() <= 32);
    if !state.arms.takes(&arm, version) {
        let theirs = version.map_or("an older Polvo".to_string(), |v| format!("Polvo {v}"));
        return Err(ApiError::conflict(
            NEEDS_UPDATE,
            format!(
                "This computer runs {theirs} and the hub runs Polvo {VERSION}. Update the older \
                 one. After updating an arm, stop it and start it again."
            ),
        ));
    }
    let token_hash = sha256_hex(AuthService::extract_bearer(&headers).unwrap_or_default());
    let workbenches = headers.get(WORKBENCHES_HEADER).cloned();
    Ok(upgrade
        .max_message_size(MAX_MESSAGE_BYTES)
        .max_frame_size(MAX_MESSAGE_BYTES)
        .on_upgrade(async move |socket| {
            let workbenches = workbenches.as_ref().map(|said| said.as_bytes());
            state.arms.hold(socket, arm, &token_hash, workbenches).await;
        }))
}

/// Takes a stream that the hub asked an arm for. Only that arm can open it, once and while the hub
/// waits: every other request gets the same answer.
pub(super) async fn stream_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Result<Response, ApiError> {
    let named = headers.get(STREAM_HEADER).and_then(|id| id.to_str().ok());
    let stream = named.and_then(|id| id.parse().ok());
    let waiting = arm_of(&state, &headers)?
        .zip(stream)
        .and_then(|(arm, stream)| state.arms.take_stream(&arm, stream))
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::UNAUTHORIZED,
                "stream_unknown",
                "The hub waits for no such stream from this arm.",
                RetryPolicy::AfterChange,
            )
        })?;
    Ok(upgrade
        .max_message_size(MAX_CHUNK)
        .max_frame_size(MAX_CHUNK)
        .on_upgrade(async move |socket| {
            // Who waited for it can be gone by now.
            let _ = waiting.send(socket);
        }))
}

/// The arm whose token the request carries.
fn arm_of(state: &AppState, headers: &HeaderMap) -> Result<Option<ArmId>, ApiError> {
    let Some(token) = AuthService::extract_bearer(headers) else {
        return Ok(None);
    };
    state
        .storage
        .arm_with_token(&sha256_hex(token))
        .map_err(ApiError::internal)
}
