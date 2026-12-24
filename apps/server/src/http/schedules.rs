//! The owner says when an event of Polvo's own comes.
//!
//! Every change answers with all the schedules, as `GET …/schedules` does. No agent reaches these
//! routes: they need the owner's login.

use axum::extract::{Path, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use chrono::Utc;

use crate::http::helpers::{Space, blocking};
use crate::http::{ApiError, ApiResult, AppState};
use crate::types::{
    API_VERSION, ScheduleId, ScheduleTime, ScheduleTimeText, SchedulesResponse, SpaceId,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/spaces/{space_id}/schedules",
            get(list_schedules_handler).post(add_schedule_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/schedules/{schedule_id}",
            put(change_schedule_handler).delete(remove_schedule_handler),
        )
}

async fn list_schedules_handler(
    State(state): State<AppState>,
    space: Space,
) -> ApiResult<SchedulesResponse> {
    blocking(move || schedules_of(&state, &space)).await
}

async fn add_schedule_handler(
    State(state): State<AppState>,
    space: Space,
    Json(sent): Json<ScheduleTimeText>,
) -> ApiResult<SchedulesResponse> {
    let time = schedule_time(sent)?;
    blocking(move || {
        let next_at = time.next_after(Utc::now());
        let added = state.storage.add_schedule(&space.id, time, next_at);
        added.map_err(ApiError::internal)?;
        schedules_of(&state, &space)
    })
    .await
}

async fn change_schedule_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, id)): Path<(SpaceId, ScheduleId)>,
    Json(sent): Json<ScheduleTimeText>,
) -> ApiResult<SchedulesResponse> {
    let time = schedule_time(sent)?;
    blocking(move || {
        let next_at = time.next_after(Utc::now());
        let storage = &state.storage;
        found(storage.change_schedule(&space.id, id, time, next_at))?;
        schedules_of(&state, &space)
    })
    .await
}

async fn remove_schedule_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, id)): Path<(SpaceId, ScheduleId)>,
) -> ApiResult<SchedulesResponse> {
    blocking(move || {
        found(state.storage.delete_schedule(&space.id, id))?;
        schedules_of(&state, &space)
    })
    .await
}

fn schedules_of(state: &AppState, space: &Space) -> ApiResult<SchedulesResponse> {
    let schedules = state.storage.schedules(&space.id);
    Ok(Json(SchedulesResponse {
        v: API_VERSION,
        schedules: schedules.map_err(ApiError::internal)?,
    }))
}

fn schedule_time(sent: ScheduleTimeText) -> Result<ScheduleTime, ApiError> {
    sent.try_into()
        .map_err(|err: String| ApiError::invalid("invalid_schedule", err))
}

fn found(changed: anyhow::Result<bool>) -> Result<(), ApiError> {
    match changed.map_err(ApiError::internal)? {
        true => Ok(()),
        false => Err(ApiError::not_found(
            "schedule_not_found",
            "This schedule was removed",
        )),
    }
}
