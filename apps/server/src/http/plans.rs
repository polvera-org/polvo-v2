use axum::Json;
use axum::extract::{Path as AxumPath, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};

use crate::http::helpers::load_space_root;
use crate::http::{AppState, authenticate, error_response};
use crate::plans::{default_dispatcher, dispatch_plan};
use crate::types::{ApiErrorEnvelope, DispatchPlanRequest, RetryPolicy};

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
