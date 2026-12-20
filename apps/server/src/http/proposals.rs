use axum::Json;
use axum::extract::{Path, Query, State};
use serde::Deserialize;
use tokio::runtime::Handle;

use crate::http::helpers::{Space, blocking};
use crate::http::{ApiError, ApiResult, AppState};
use crate::proposals::{apply_proposal, record_proposal_resolved, reject_proposal, steer_proposal};
use crate::types::{
    API_VERSION, ProposalDecisionResponse, ProposalId, ProposalListResponse, ProposalRecord,
    ProposalState, SpaceId, SteerProposalRequest, ThreadId,
};

#[derive(Debug, Deserialize)]
pub struct ProposalListQuery {
    pub state: Option<String>,
    pub thread_id: Option<ThreadId>,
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
            ProposalState::try_from(s)
                .map_err(|_| ApiError::invalid("invalid_state", "Unknown proposal state"))
        })
        .transpose()?;
    let proposals = state
        .storage
        .list_proposals(&space.id, state_filter, query.thread_id.as_ref())
        .map_err(|_| ApiError::internal("Failed to list proposals"))?;
    Ok(Json(ProposalListResponse {
        v: API_VERSION,
        space_id: space.id,
        proposals,
    }))
}

pub async fn get_proposal_handler(
    State(state): State<AppState>,
    Path((space_id, proposal_id)): Path<(SpaceId, ProposalId)>,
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
    Path((_, proposal_id)): Path<(SpaceId, ProposalId)>,
) -> ApiResult<ProposalDecisionResponse> {
    // The event belongs to the decision, so it is sent even when the caller hangs up.
    blocking(move || {
        let decided = apply_proposal(&state.storage, &space.id, &space.root, &proposal_id)?;
        Handle::current().block_on(decision_response(&state, decided))
    })
    .await
}

pub async fn reject_proposal_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, proposal_id)): Path<(SpaceId, ProposalId)>,
) -> ApiResult<ProposalDecisionResponse> {
    let decided = reject_proposal(&state.storage, &space.id, &proposal_id)?;
    decision_response(&state, decided).await
}

pub async fn steer_proposal_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, proposal_id)): Path<(SpaceId, ProposalId)>,
    Json(req): Json<SteerProposalRequest>,
) -> ApiResult<ProposalDecisionResponse> {
    let decided = steer_proposal(&state.storage, &space.id, &proposal_id, &req.feedback)?;
    decision_response(&state, decided).await
}

async fn decision_response(
    state: &AppState,
    (proposal, idempotent): (ProposalRecord, bool),
) -> ApiResult<ProposalDecisionResponse> {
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
