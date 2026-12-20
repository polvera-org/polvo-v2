use axum::Json;
use axum::extract::{Path, Query, State};
use serde::Deserialize;

use crate::http::helpers::Space;
use crate::http::{ApiError, ApiResult, AppState};
use crate::plans::{
    cancel_plan_run, default_dispatcher, dispatch_plan, retry_plan_node, revise_plan,
};
use crate::types::{
    API_VERSION, AgentId, DispatchPlanRequest, NodeId, PlanRunId, PlanRunListResponse,
    PlanRunSnapshot, RetryPlanNodeRequest, RevisePlanRequest, SpaceId, ThreadId,
};

const PLAN_LIST_LIMIT: usize = 40;

#[derive(Debug, Deserialize)]
pub struct PlanListQuery {
    pub source_path: Option<String>,
    pub parent_thread_id: Option<String>,
}

pub async fn dispatch_plan_handler(
    State(state): State<AppState>,
    space: Space,
    Json(req): Json<DispatchPlanRequest>,
) -> ApiResult<PlanRunSnapshot> {
    let dispatcher = match &req.dispatcher_agent_id {
        Some(id) if !id.as_str().trim().is_empty() => id.clone(),
        _ => main_agent(&space)?,
    };
    let snapshot = dispatch_plan(&state.turns, &space.id, &space.root, &dispatcher, &req)
        .map_err(|e| ApiError::invalid("invalid_plan", e))?;
    Ok(Json(snapshot))
}

pub async fn list_plan_runs_handler(
    State(state): State<AppState>,
    space: Space,
    Query(query): Query<PlanListQuery>,
) -> ApiResult<PlanRunListResponse> {
    let mut runs = state
        .storage
        .list_plan_runs(&space.id)
        .map_err(|_| ApiError::internal("Failed to list plan runs"))?;
    let wanted = |filter: Option<String>| {
        filter
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };
    if let Some(path) = wanted(query.source_path) {
        runs.retain(|run| run.source_path.as_ref() == Some(&path));
    }
    if let Some(thread_id) = wanted(query.parent_thread_id).map(ThreadId::from) {
        runs.retain(|run| run.parent_thread_id.as_ref() == Some(&thread_id));
    }
    runs.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    runs.truncate(PLAN_LIST_LIMIT);
    Ok(Json(PlanRunListResponse {
        v: API_VERSION,
        space_id: space.id,
        runs,
    }))
}

pub async fn get_plan_run_handler(
    State(state): State<AppState>,
    Path((space_id, plan_run_id)): Path<(SpaceId, PlanRunId)>,
) -> ApiResult<PlanRunSnapshot> {
    load_plan_run(&state, &space_id, &plan_run_id).map(Json)
}

pub async fn cancel_plan_run_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, plan_run_id)): Path<(SpaceId, PlanRunId)>,
) -> ApiResult<PlanRunSnapshot> {
    load_plan_run(&state, &space.id, &plan_run_id)?;
    let snapshot = cancel_plan_run(&state.turns, &space.id, &plan_run_id)
        .await
        .map_err(|_| ApiError::internal("Failed to cancel plan run"))?;
    Ok(Json(snapshot))
}

pub async fn retry_plan_node_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, plan_run_id, node_id)): Path<(SpaceId, PlanRunId, NodeId)>,
    body: Option<Json<RetryPlanNodeRequest>>,
) -> ApiResult<PlanRunSnapshot> {
    let graph_revision = body.and_then(|Json(req)| req.graph_revision);
    let snapshot = retry_plan_node(
        &state.turns,
        &space.id,
        &plan_run_id,
        &node_id,
        graph_revision,
    )
    .map_err(|e| plan_change_error("invalid_retry", e))?;
    Ok(Json(snapshot))
}

pub async fn revise_plan_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, plan_run_id)): Path<(SpaceId, PlanRunId)>,
    Json(req): Json<RevisePlanRequest>,
) -> ApiResult<PlanRunSnapshot> {
    let snapshot = revise_plan(
        &state.turns,
        &space.id,
        &space.root,
        &main_agent(&space)?,
        &plan_run_id,
        &req,
    )
    .map_err(|e| plan_change_error("invalid_revise", e))?;
    Ok(Json(snapshot))
}

fn main_agent(space: &Space) -> Result<AgentId, ApiError> {
    default_dispatcher(&space.root, &space.id).map_err(|e| ApiError::fixable("invalid_space", e))
}

fn load_plan_run(
    state: &AppState,
    space_id: &SpaceId,
    plan_run_id: &PlanRunId,
) -> Result<PlanRunSnapshot, ApiError> {
    state
        .storage
        .get_plan_run(space_id, plan_run_id)
        .map_err(|_| ApiError::internal("Failed to load plan run"))?
        .ok_or_else(|| ApiError::not_found("plan_run_not_found", "Plan run not found"))
}

fn plan_change_error(code: &str, err: anyhow::Error) -> ApiError {
    let message = err.to_string();
    if message.contains("not found") {
        ApiError::not_found("plan_run_not_found", message)
    } else if message.contains("stale graph revision") {
        ApiError::conflict("stale_graph_revision", message)
    } else {
        ApiError::invalid(code, message)
    }
}
