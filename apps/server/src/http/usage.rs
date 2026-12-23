use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::http::helpers::{Space, blocking};
use crate::http::{ApiError, ApiResult, AppState};
use crate::types::{ActivityResponse, RunId, SpaceId, SpaceUsageSummaryResponse};

pub async fn get_space_usage_handler(
    State(state): State<AppState>,
    Path(space_id): Path<SpaceId>,
) -> ApiResult<SpaceUsageSummaryResponse> {
    let summary = state
        .storage
        .get_space_usage_summary(&space_id)
        .map_err(ApiError::internal)?;
    Ok(Json(summary))
}

#[derive(Deserialize)]
pub struct ActivityQuery {
    since: DateTime<Utc>,
}

pub async fn get_activity_handler(
    State(state): State<AppState>,
    space: Space,
    Query(query): Query<ActivityQuery>,
) -> ApiResult<ActivityResponse> {
    blocking(move || {
        let activity = state.storage.get_activity(&space.id, query.since);
        Ok(Json(activity.map_err(ApiError::internal)?))
    })
    .await
}

/// The owner has seen how a turn ended: it no longer waits for him on the Overview.
pub async fn dismiss_run_handler(
    State(state): State<AppState>,
    Path((space_id, run_id)): Path<(SpaceId, RunId)>,
) -> Result<StatusCode, ApiError> {
    blocking(move || {
        let found = state.storage.dismiss_run(&space_id, &run_id);
        if !found.map_err(ApiError::internal)? {
            return Err(ApiError::not_found(
                "run_not_found",
                "The space has no turn with this id that has ended",
            ));
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}
