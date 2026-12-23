use axum::Json;
use axum::extract::{Query, State};
use serde::Deserialize;

use crate::http::helpers::Space;
use crate::http::{ApiError, ApiResult, AppState};
use crate::types::{API_VERSION, DelegationsResponse, ThreadId};

#[derive(Deserialize)]
pub struct DelegationsQuery {
    parent_thread_id: ThreadId,
}

/// Everything a chat gave to teammates, oldest first.
pub async fn list_delegations_handler(
    State(state): State<AppState>,
    space: Space,
    Query(query): Query<DelegationsQuery>,
) -> ApiResult<DelegationsResponse> {
    let delegations = state
        .storage
        .list_delegations(&space.id, &query.parent_thread_id)
        .map_err(ApiError::internal)?;
    Ok(Json(DelegationsResponse {
        v: API_VERSION,
        space_id: space.id,
        delegations,
    }))
}
