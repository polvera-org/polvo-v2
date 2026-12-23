use axum::Json;
use axum::extract::{Path, Query, State};
use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::http::helpers::{Space, blocking};
use crate::http::{ApiError, ApiResult, AppState};
use crate::types::{ActivityResponse, SpaceId, SpaceUsageSummaryResponse};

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
