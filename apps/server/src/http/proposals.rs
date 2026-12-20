use axum::Json;
use axum::extract::{Path, Query, State};
use serde::Deserialize;

use crate::http::helpers::Space;
use crate::http::{ApiError, ApiResult, AppState};
use crate::proposals::{
    ApplyError, apply_proposal, record_proposal_resolved, reject_proposal, steer_proposal,
};
use crate::types::{
    API_VERSION, ProposalDecisionResponse, ProposalListResponse, ProposalRecord, ProposalState,
    SteerProposalRequest,
};

#[derive(Debug, Deserialize)]
pub struct ProposalListQuery {
    pub state: Option<String>,
    pub thread_id: Option<String>,
}

pub async fn list_proposals_handler(
    State(state): State<AppState>,
    space: Space,
    Query(query): Query<ProposalListQuery>,
) -> ApiResult<ProposalListResponse> {
    let state_filter = query
        .state
        .as_deref()
        .map(|s| {
            ProposalState::parse(s)
                .ok_or_else(|| ApiError::invalid("invalid_state", "Unknown proposal state"))
        })
        .transpose()?;
    let proposals = state
        .storage
        .list_proposals(&space.id, state_filter, query.thread_id.as_deref())
        .map_err(|_| ApiError::internal("Failed to list proposals"))?;
    Ok(Json(ProposalListResponse {
        v: API_VERSION,
        space_id: space.id,
        proposals,
    }))
}

pub async fn get_proposal_handler(
    State(state): State<AppState>,
    Path((space_id, proposal_id)): Path<(String, String)>,
) -> ApiResult<ProposalRecord> {
    let proposal = state
        .storage
        .get_proposal(&space_id, &proposal_id)
        .map_err(|_| ApiError::internal("Failed to load proposal"))?
        .ok_or_else(|| ApiError::not_found("proposal_not_found", "Proposal not found"))?;
    Ok(Json(proposal))
}

pub async fn apply_proposal_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, proposal_id)): Path<(String, String)>,
) -> ApiResult<ProposalDecisionResponse> {
    let decided = apply_proposal(&state.storage, &space.id, &space.root, &proposal_id);
    decision_response(&state, decided).await
}

pub async fn reject_proposal_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, proposal_id)): Path<(String, String)>,
) -> ApiResult<ProposalDecisionResponse> {
    let decided = reject_proposal(&state.storage, &space.id, &proposal_id);
    decision_response(&state, decided).await
}

pub async fn steer_proposal_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, proposal_id)): Path<(String, String)>,
    Json(req): Json<SteerProposalRequest>,
) -> ApiResult<ProposalDecisionResponse> {
    let decided = steer_proposal(&state.storage, &space.id, &proposal_id, &req.feedback);
    decision_response(&state, decided).await
}

async fn decision_response(
    state: &AppState,
    decided: Result<(ProposalRecord, bool), ApplyError>,
) -> ApiResult<ProposalDecisionResponse> {
    let (proposal, idempotent) = decided?;
    if !idempotent
        && let Ok(Some(env)) =
            record_proposal_resolved(&state.storage, &proposal, proposal.state.as_str())
    {
        state.hub.publish(env).await;
    }
    Ok(Json(ProposalDecisionResponse {
        v: API_VERSION,
        applied: proposal.state == ProposalState::Applied,
        idempotent,
        proposal,
    }))
}
