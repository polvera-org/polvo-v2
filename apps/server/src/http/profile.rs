use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;

use crate::http::{ApiError, ApiResult, AppState};
use crate::spaces::owner::{read_owner_profile, save_owner_profile};
use crate::types::{
    API_VERSION, OwnerName, OwnerProfile, OwnerProfileResponse, SaveOwnerProfileRequest,
};

pub(super) async fn get_profile_handler(
    State(state): State<AppState>,
) -> ApiResult<OwnerProfileResponse> {
    Ok(Json(OwnerProfileResponse {
        v: API_VERSION,
        profile: read_owner_profile(&state.data_dir),
    }))
}

pub(super) async fn save_profile_handler(
    State(state): State<AppState>,
    Json(req): Json<SaveOwnerProfileRequest>,
) -> Result<StatusCode, ApiError> {
    let profile = OwnerProfile {
        name: OwnerName::try_from(req.name)
            .map_err(|why| ApiError::invalid("invalid_name", why))?,
        language: req.language,
    };
    save_owner_profile(&state.data_dir, &profile).map_err(ApiError::internal)?;
    Ok(StatusCode::NO_CONTENT)
}
