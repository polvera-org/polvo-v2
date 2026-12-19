use axum::Json;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;

use crate::http::helpers::load_space_root;
use crate::http::{AppState, authenticate, error_response};
use crate::proposals::{
    ApplyError, apply_error_message, apply_proposal, record_proposal_resolved, reject_proposal,
    steer_proposal,
};
use crate::types::{
    API_VERSION, ApiErrorEnvelope, ProposalDecisionResponse, ProposalListResponse, ProposalState,
    RetryPolicy, SteerProposalRequest,
};

#[derive(Debug, Deserialize)]
pub struct ProposalListQuery {
    pub state: Option<String>,
    pub thread_id: Option<String>,
}

pub async fn list_proposals_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    Query(query): Query<ProposalListQuery>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }
    if let Err(resp) = load_space_root(&state, &space_id) {
        return resp;
    }
    let state_filter = match query.state.as_deref() {
        Some(s) => match ProposalState::parse(s) {
            Some(st) => Some(st),
            None => {
                return error_response(
                    StatusCode::BAD_REQUEST,
                    ApiErrorEnvelope::new(
                        "invalid_state",
                        "Unknown proposal state",
                        RetryPolicy::Never,
                    ),
                );
            }
        },
        None => None,
    };
    match state
        .storage
        .store()
        .list_proposals(&space_id, state_filter, query.thread_id.as_deref())
    {
        Ok(proposals) => (
            StatusCode::OK,
            Json(ProposalListResponse {
                v: API_VERSION,
                space_id,
                proposals,
            }),
        )
            .into_response(),
        Err(_) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new(
                "internal_error",
                "Failed to list proposals",
                RetryPolicy::Safe,
            ),
        ),
    }
}

pub async fn get_proposal_handler(
    State(state): State<AppState>,
    AxumPath((space_id, proposal_id)): AxumPath<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }
    match state.storage.store().get_proposal(&space_id, &proposal_id) {
        Ok(Some(proposal)) => (StatusCode::OK, Json(proposal)).into_response(),
        Ok(None) => error_response(
            StatusCode::NOT_FOUND,
            ApiErrorEnvelope::new(
                "proposal_not_found",
                "Proposal not found",
                RetryPolicy::Never,
            ),
        ),
        Err(_) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new(
                "internal_error",
                "Failed to load proposal",
                RetryPolicy::Safe,
            ),
        ),
    }
}

pub async fn apply_proposal_handler(
    State(state): State<AppState>,
    AxumPath((space_id, proposal_id)): AxumPath<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    decide(
        &state,
        &headers,
        &uri,
        &space_id,
        &proposal_id,
        Decision::Apply,
        None,
    )
    .await
}

pub async fn reject_proposal_handler(
    State(state): State<AppState>,
    AxumPath((space_id, proposal_id)): AxumPath<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    decide(
        &state,
        &headers,
        &uri,
        &space_id,
        &proposal_id,
        Decision::Reject,
        None,
    )
    .await
}

pub async fn steer_proposal_handler(
    State(state): State<AppState>,
    AxumPath((space_id, proposal_id)): AxumPath<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
    Json(req): Json<SteerProposalRequest>,
) -> Response {
    decide(
        &state,
        &headers,
        &uri,
        &space_id,
        &proposal_id,
        Decision::Steer,
        Some(req.feedback),
    )
    .await
}

enum Decision {
    Apply,
    Reject,
    Steer,
}

async fn decide(
    state: &AppState,
    headers: &HeaderMap,
    uri: &Uri,
    space_id: &str,
    proposal_id: &str,
    decision: Decision,
    feedback: Option<String>,
) -> Response {
    if let Err(resp) = authenticate(state, headers, uri, true).await {
        return resp;
    }
    let root = match load_space_root(state, space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let result = match decision {
        Decision::Apply => apply_proposal(&state.storage, space_id, &root, proposal_id),
        Decision::Reject => reject_proposal(&state.storage, space_id, proposal_id),
        Decision::Steer => steer_proposal(
            &state.storage,
            space_id,
            proposal_id,
            feedback.as_deref().unwrap_or(""),
        ),
    };
    match result {
        Ok((proposal, idempotent)) => {
            let label = match proposal.state {
                ProposalState::Applied => "applied",
                ProposalState::Rejected => "rejected",
                ProposalState::Steered => "steered",
                other => other.as_str(),
            };
            if !idempotent
                && let Ok(Some(env)) = record_proposal_resolved(&state.storage, &proposal, label)
            {
                state.hub.publish(env).await;
            }
            (
                StatusCode::OK,
                Json(ProposalDecisionResponse {
                    v: API_VERSION,
                    applied: proposal.state == ProposalState::Applied,
                    idempotent,
                    proposal,
                }),
            )
                .into_response()
        }
        Err(err) => map_apply_error(err),
    }
}

fn map_apply_error(err: ApplyError) -> Response {
    match err {
        ApplyError::NotFound => error_response(
            StatusCode::NOT_FOUND,
            ApiErrorEnvelope::new(
                "proposal_not_found",
                "Proposal not found",
                RetryPolicy::Never,
            ),
        ),
        ApplyError::StaleBase {
            path,
            current_revision,
        } => error_response(
            StatusCode::CONFLICT,
            ApiErrorEnvelope::new(
                "stale_base",
                format!(
                    "Stale base for {path} (current {current_revision}); owner edits were preserved"
                ),
                RetryPolicy::AfterChange,
            )
            .with_repair("Compare the current file with the proposal and regenerate if needed."),
        ),
        ApplyError::InvalidSchema(msg) => error_response(
            StatusCode::BAD_REQUEST,
            ApiErrorEnvelope::new("invalid_schema", msg, RetryPolicy::AfterChange),
        ),
        ApplyError::NotPending(state) => error_response(
            StatusCode::CONFLICT,
            ApiErrorEnvelope::new(
                "proposal_not_pending",
                format!("Proposal is {}", state.as_str()),
                RetryPolicy::Never,
            ),
        ),
        ApplyError::Other(_) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new(
                "internal_error",
                apply_error_message(&err),
                RetryPolicy::Safe,
            ),
        ),
    }
}
