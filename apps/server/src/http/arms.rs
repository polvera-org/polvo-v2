//! The owner makes codes, and sees and removes arms. A computer joins with a code.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use chrono::{Duration, SecondsFormat, Utc};

use crate::arms::{CODE_MINUTES, CodeRefusal};
use crate::auth::{generate_token, sha256_hex};
use crate::http::security::accepted;
use crate::http::{ApiError, ApiResult, AppState};
use crate::types::{
    API_VERSION, ArmCodeResponse, ArmId, ArmName, ArmsResponse, JoinRequest, JoinResponse,
};

/// The longest body of a join: a code and a name of 80 characters, each written as `\u` escapes.
pub(super) const MAX_JOIN_BYTES: usize = 1024;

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
        arms: state.storage.arms().map_err(ApiError::internal)?,
    }))
}

pub(super) async fn remove_arm_handler(
    State(state): State<AppState>,
    Path(id): Path<ArmId>,
) -> Result<StatusCode, ApiError> {
    if !state.storage.delete_arm(&id).map_err(ApiError::internal)? {
        return Err(ApiError::not_found("arm_not_found", "There is no such arm"));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Trades a code for the arm's token. A code that is refused counts as a wrong try, also a used or
/// an expired one: who has an old code must not be able to end the wait after wrong passwords.
pub(super) async fn join_handler(
    State(state): State<AppState>,
    Json(req): Json<JoinRequest>,
) -> ApiResult<JoinResponse> {
    let name = ArmName::try_from(req.name).map_err(|why| ApiError::fixable("invalid_name", why))?;
    let token = generate_token();
    let token_hash = sha256_hex(&token);
    let (codes, storage) = (state.join_codes.clone(), state.storage.clone());
    let attempt = state
        .auth
        .attempt(move || codes.trade(&req.code, || storage.add_arm(&name, &token_hash)))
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
