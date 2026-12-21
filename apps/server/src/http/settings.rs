use std::io::ErrorKind;
use std::path::Path;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;

use crate::http::{ApiError, ApiResult, AppState};
use crate::spaces::schema::atomic_write;
use crate::types::{API_VERSION, UserSettings, UserSettingsResponse};

/// The choices of the owner that every device shares, as a file in the data folder.
const SETTINGS_FILE: &str = "settings.json";

/// A file that cannot be read gives the defaults, so it never keeps the owner out.
fn read_settings(data_dir: &Path) -> UserSettings {
    let read = std::fs::read(data_dir.join(SETTINGS_FILE));
    let parsed = match read {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|err| err.to_string()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(UserSettings::default()),
        Err(err) => Err(err.to_string()),
    };
    parsed.unwrap_or_else(|error| {
        tracing::warn!(%error, "could not read {SETTINGS_FILE}; using the defaults");
        UserSettings::default()
    })
}

pub(super) async fn get_settings_handler(
    State(state): State<AppState>,
) -> ApiResult<UserSettingsResponse> {
    Ok(Json(UserSettingsResponse {
        v: API_VERSION,
        settings: read_settings(&state.data_dir),
    }))
}

pub(super) async fn save_settings_handler(
    State(state): State<AppState>,
    Json(settings): Json<UserSettings>,
) -> Result<StatusCode, ApiError> {
    let text = serde_json::to_string_pretty(&settings).map_err(ApiError::internal)?;
    atomic_write(&state.data_dir.join(SETTINGS_FILE), text.as_bytes())
        .map_err(ApiError::internal)?;
    Ok(StatusCode::NO_CONTENT)
}
