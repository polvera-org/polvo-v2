use axum::Json;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;

use crate::http::helpers::load_space_root;
use crate::http::{AppState, authenticate, error_response};
use crate::plans::{
    cancel_plan_run, default_dispatcher, dispatch_plan, retry_plan_node, revise_plan,
};
use crate::types::{
    API_VERSION, ApiErrorEnvelope, DispatchPlanRequest, PlanRunListResponse, RetryPlanNodeRequest,
    RetryPolicy, RevisePlanRequest,
};

const PLAN_LIST_LIMIT: usize = 40;

#[derive(Debug, Deserialize)]
pub struct PlanListQuery {
    pub source_path: Option<String>,
    pub parent_thread_id: Option<String>,
}

pub async fn dispatch_plan_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
    Json(req): Json<DispatchPlanRequest>,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let dispatcher = match req
        .dispatcher_agent_id
        .clone()
        .filter(|s| !s.trim().is_empty())
    {
        Some(id) => id,
        None => match default_dispatcher(&root, &space_id) {
            Ok(id) => id,
            Err(e) => {
                return error_response(
                    StatusCode::BAD_REQUEST,
                    ApiErrorEnvelope::new("invalid_space", e.to_string(), RetryPolicy::AfterChange),
                );
            }
        },
    };
    match dispatch_plan(
        &state.storage,
        &state.hub,
        state.runtime.clone(),
        &space_id,
        &root,
        &dispatcher,
        &req,
    ) {
        Ok(snapshot) => (StatusCode::OK, Json(snapshot)).into_response(),
        Err(e) => error_response(
            StatusCode::BAD_REQUEST,
            ApiErrorEnvelope::new("invalid_plan", e.to_string(), RetryPolicy::Never),
        ),
    }
}

pub async fn list_plan_runs_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    Query(query): Query<PlanListQuery>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }
    if let Err(resp) = load_space_root(&state, &space_id) {
        return resp;
    }
    match state.storage.store().list_plan_runs(&space_id) {
        Ok(mut runs) => {
            if let Some(path) = query
                .source_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                runs.retain(|run| run.source_path.as_deref() == Some(path));
            }
            if let Some(thread_id) = query
                .parent_thread_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                runs.retain(|run| run.parent_thread_id.as_deref() == Some(thread_id));
            }
            runs.sort_by(|a, b| b.created_at.cmp(&a.created_at));
            runs.truncate(PLAN_LIST_LIMIT);
            (
                StatusCode::OK,
                Json(PlanRunListResponse {
                    v: API_VERSION,
                    space_id,
                    runs,
                }),
            )
                .into_response()
        }
        Err(_) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new(
                "internal_error",
                "Failed to list plan runs",
                RetryPolicy::Safe,
            ),
        ),
    }
}

pub async fn get_plan_run_handler(
    State(state): State<AppState>,
    AxumPath((space_id, plan_run_id)): AxumPath<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }
    match state.storage.store().get_plan_run(&space_id, &plan_run_id) {
        Ok(Some(snapshot)) => (StatusCode::OK, Json(snapshot)).into_response(),
        Ok(None) => error_response(
            StatusCode::NOT_FOUND,
            ApiErrorEnvelope::new(
                "plan_run_not_found",
                "Plan run not found",
                RetryPolicy::Never,
            ),
        ),
        Err(_) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new(
                "internal_error",
                "Failed to load plan run",
                RetryPolicy::Safe,
            ),
        ),
    }
}

pub async fn cancel_plan_run_handler(
    State(state): State<AppState>,
    AxumPath((space_id, plan_run_id)): AxumPath<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    if let Err(resp) = load_space_root(&state, &space_id) {
        return resp;
    }
    match state.storage.store().get_plan_run(&space_id, &plan_run_id) {
        Ok(None) => {
            return error_response(
                StatusCode::NOT_FOUND,
                ApiErrorEnvelope::new(
                    "plan_run_not_found",
                    "Plan run not found",
                    RetryPolicy::Never,
                ),
            );
        }
        Err(_) => {
            return error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorEnvelope::new(
                    "internal_error",
                    "Failed to load plan run",
                    RetryPolicy::Safe,
                ),
            );
        }
        Ok(Some(_)) => {}
    }
    match cancel_plan_run(
        &state.storage,
        &state.hub,
        state.runtime.clone(),
        &space_id,
        &plan_run_id,
    )
    .await
    {
        Ok(snapshot) => (StatusCode::OK, Json(snapshot)).into_response(),
        Err(_) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new(
                "internal_error",
                "Failed to cancel plan run",
                RetryPolicy::Safe,
            ),
        ),
    }
}

pub async fn retry_plan_node_handler(
    State(state): State<AppState>,
    AxumPath((space_id, plan_run_id, node_id)): AxumPath<(String, String, String)>,
    headers: HeaderMap,
    uri: Uri,
    body: Option<Json<RetryPlanNodeRequest>>,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    if let Err(resp) = load_space_root(&state, &space_id) {
        return resp;
    }
    let graph_revision = body.and_then(|Json(req)| req.graph_revision);
    match retry_plan_node(
        &state.storage,
        &state.hub,
        state.runtime.clone(),
        &space_id,
        &plan_run_id,
        &node_id,
        graph_revision,
    ) {
        Ok(snapshot) => (StatusCode::OK, Json(snapshot)).into_response(),
        Err(e) => map_retry_error(e),
    }
}

pub async fn revise_plan_handler(
    State(state): State<AppState>,
    AxumPath((space_id, plan_run_id)): AxumPath<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
    Json(req): Json<RevisePlanRequest>,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let dispatcher = match default_dispatcher(&root, &space_id) {
        Ok(id) => id,
        Err(e) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                ApiErrorEnvelope::new("invalid_space", e.to_string(), RetryPolicy::AfterChange),
            );
        }
    };
    match revise_plan(
        &state.storage,
        &state.hub,
        state.runtime.clone(),
        &space_id,
        &root,
        &dispatcher,
        &plan_run_id,
        &req,
    ) {
        Ok(snapshot) => (StatusCode::OK, Json(snapshot)).into_response(),
        Err(e) => map_revise_error(e),
    }
}

fn map_revise_error(err: anyhow::Error) -> Response {
    let message = err.to_string();
    if message.contains("not found") {
        return error_response(
            StatusCode::NOT_FOUND,
            ApiErrorEnvelope::new("plan_run_not_found", message, RetryPolicy::Never),
        );
    }
    if message.contains("stale graph revision") {
        return error_response(
            StatusCode::CONFLICT,
            ApiErrorEnvelope::new("stale_graph_revision", message, RetryPolicy::AfterChange),
        );
    }
    error_response(
        StatusCode::BAD_REQUEST,
        ApiErrorEnvelope::new("invalid_revise", message, RetryPolicy::Never),
    )
}

fn map_retry_error(err: anyhow::Error) -> Response {
    let message = err.to_string();
    if message.contains("not found") {
        return error_response(
            StatusCode::NOT_FOUND,
            ApiErrorEnvelope::new("plan_run_not_found", message, RetryPolicy::Never),
        );
    }
    if message.contains("stale graph revision") {
        return error_response(
            StatusCode::CONFLICT,
            ApiErrorEnvelope::new("stale_graph_revision", message, RetryPolicy::AfterChange),
        );
    }
    error_response(
        StatusCode::BAD_REQUEST,
        ApiErrorEnvelope::new("invalid_retry", message, RetryPolicy::Never),
    )
}
