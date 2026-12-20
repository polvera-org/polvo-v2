use axum::Json;
use axum::extract::{Path, State};

use crate::http::{ApiError, ApiResult, AppState};
use crate::types::{SpaceId, SpaceUsageSummaryResponse};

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
