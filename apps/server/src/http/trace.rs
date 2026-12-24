use axum::Json;
use axum::extract::{Path, State};

use crate::http::helpers::{Space, blocking};
use crate::http::{ApiError, ApiResult, AppState};
use crate::types::{RunId, RunTrace, SpaceId};

/// One turn as a trace, for Logs.
pub async fn get_trace_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, run_id)): Path<(SpaceId, RunId)>,
) -> ApiResult<RunTrace> {
    blocking(move || {
        let trace = state.storage.get_run_trace(&space.id, &run_id);
        let trace = trace.map_err(ApiError::internal)?;
        trace.map(Json).ok_or_else(|| {
            ApiError::not_found("run_not_found", "The space has no turn with this id")
        })
    })
    .await
}
