use axum::extract::{Path as AxumPath, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::Json;

use crate::broker::CredentialBroker;
use crate::http::{AppState, authenticate, error_response};
use crate::runtime::providers::ALLOWLISTED_API_PROVIDERS;
use crate::types::{
    API_VERSION, ApiErrorEnvelope, RetryPolicy, UpsertProviderAccountRequest,
    UpsertServiceCredentialRequest, UpsertSpaceGitAuthRequest,
};

pub async fn list_provider_accounts_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }
    match state.storage.list_provider_accounts() {
        Ok(accounts) => (
            StatusCode::OK,
            Json(serde_json::json!({ "v": API_VERSION, "accounts": accounts })),
        )
            .into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("internal_error", e.to_string(), RetryPolicy::Safe),
        ),
    }
}

pub async fn upsert_provider_account_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    uri: Uri,
    Json(req): Json<UpsertProviderAccountRequest>,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    if !ALLOWLISTED_API_PROVIDERS.contains(&req.provider.as_str()) {
        return error_response(
            StatusCode::BAD_REQUEST,
            ApiErrorEnvelope::new(
                "unsupported_provider",
                format!("Unsupported provider '{}'", req.provider),
                RetryPolicy::Never,
            ),
        );
    }
    if req.alias.trim().is_empty() || req.secret.trim().is_empty() {
        return error_response(
            StatusCode::BAD_REQUEST,
            ApiErrorEnvelope::new(
                "invalid_credential",
                "Both alias and secret are required",
                RetryPolicy::AfterChange,
            ),
        );
    }

    let encrypted = match state.secrets.encrypt(req.secret.trim()) {
        Ok(e) => e,
        Err(e) => {
            return error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorEnvelope::new("encryption_failed", e.to_string(), RetryPolicy::Safe),
            );
        }
    };

    let currency = req.currency.as_deref().unwrap_or("USD");
    match state.storage.upsert_provider_account(
        &req.provider,
        req.alias.trim(),
        &encrypted,
        req.billing_space_id.as_deref(),
        req.monthly_fee_cents,
        currency,
        req.billing_month.as_deref(),
    ) {
        Ok(info) => (StatusCode::OK, Json(info)).into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("internal_error", e.to_string(), RetryPolicy::Safe),
        ),
    }
}

pub async fn delete_provider_account_handler(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    match state.storage.delete_provider_account(&id) {
        Ok(true) => (
            StatusCode::OK,
            Json(serde_json::json!({ "v": API_VERSION, "deleted": id })),
        )
            .into_response(),
        Ok(false) => error_response(
            StatusCode::NOT_FOUND,
            ApiErrorEnvelope::new("not_found", "Provider account not found", RetryPolicy::Never),
        ),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("internal_error", e.to_string(), RetryPolicy::Safe),
        ),
    }
}

pub async fn list_service_credentials_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }
    match state.storage.list_service_credentials(&space_id) {
        Ok(credentials) => (
            StatusCode::OK,
            Json(serde_json::json!({ "v": API_VERSION, "credentials": credentials })),
        )
            .into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("internal_error", e.to_string(), RetryPolicy::Safe),
        ),
    }
}

pub async fn upsert_service_credential_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
    Json(req): Json<UpsertServiceCredentialRequest>,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    let normalized_origin = match CredentialBroker::validate_upstream_origin(&req.upstream_origin) {
        Ok(o) => o,
        Err(e) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                ApiErrorEnvelope::new("invalid_origin", e.to_string(), RetryPolicy::AfterChange),
            );
        }
    };
    if !matches!(req.scheme.as_str(), "bearer" | "api_key_header" | "basic") {
        return error_response(
            StatusCode::BAD_REQUEST,
            ApiErrorEnvelope::new(
                "invalid_scheme",
                "scheme must be bearer, api_key_header, or basic",
                RetryPolicy::Never,
            ),
        );
    }
    if req.alias.trim().is_empty() || req.secret.trim().is_empty() {
        return error_response(
            StatusCode::BAD_REQUEST,
            ApiErrorEnvelope::new(
                "invalid_credential",
                "Both alias and secret are required",
                RetryPolicy::AfterChange,
            ),
        );
    }
    let encrypted = match state.secrets.encrypt(req.secret.trim()) {
        Ok(e) => e,
        Err(e) => {
            return error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorEnvelope::new("encryption_failed", e.to_string(), RetryPolicy::Safe),
            );
        }
    };
    let header_name = req.header_name.as_deref().unwrap_or("Authorization");
    match state.storage.upsert_service_credential(
        &space_id,
        req.alias.trim(),
        &normalized_origin,
        &req.scheme,
        header_name,
        &encrypted,
    ) {
        Ok(info) => (StatusCode::OK, Json(info)).into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("internal_error", e.to_string(), RetryPolicy::Safe),
        ),
    }
}

pub async fn delete_service_credential_handler(
    State(state): State<AppState>,
    AxumPath((space_id, id)): AxumPath<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    match state.storage.delete_service_credential(&space_id, &id) {
        Ok(Some(alias)) => {
            // Immediate revocation at the live credential broker!
            if let Some(broker) = &state.broker {
                broker.revoke_credential(&space_id, &alias).await;
            }
            (
                StatusCode::OK,
                Json(serde_json::json!({ "v": API_VERSION, "deleted": id, "revoked_alias": alias })),
            )
                .into_response()
        }
        Ok(None) => error_response(
            StatusCode::NOT_FOUND,
            ApiErrorEnvelope::new("not_found", "Service credential not found", RetryPolicy::Never),
        ),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("internal_error", e.to_string(), RetryPolicy::Safe),
        ),
    }
}

pub async fn get_space_git_auth_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }
    match state.storage.get_space_git_auth(&space_id) {
        Ok(info) => (StatusCode::OK, Json(info)).into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("internal_error", e.to_string(), RetryPolicy::Safe),
        ),
    }
}

pub async fn upsert_space_git_auth_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
    Json(req): Json<UpsertSpaceGitAuthRequest>,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    if req.provider_host.trim().is_empty() || req.token.trim().is_empty() {
        return error_response(
            StatusCode::BAD_REQUEST,
            ApiErrorEnvelope::new(
                "invalid_git_auth",
                "provider_host and token are required",
                RetryPolicy::AfterChange,
            ),
        );
    }
    let encrypted = match state.secrets.encrypt(req.token.trim()) {
        Ok(e) => e,
        Err(e) => {
            return error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorEnvelope::new("encryption_failed", e.to_string(), RetryPolicy::Safe),
            );
        }
    };
    let username = req.username.as_deref().unwrap_or("x-access-token");
    match state
        .storage
        .upsert_space_git_auth(&space_id, req.provider_host.trim(), username, &encrypted)
    {
        Ok(info) => (StatusCode::OK, Json(info)).into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("internal_error", e.to_string(), RetryPolicy::Safe),
        ),
    }
}

pub async fn delete_space_git_auth_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    let _ = state.storage.delete_space_git_auth(&space_id);
    if let Some(broker) = &state.broker {
        broker.revoke_credential(&space_id, "__space_git__").await;
    }
    (
        StatusCode::OK,
        Json(serde_json::json!({ "v": API_VERSION, "disconnected": true })),
    )
        .into_response()
}

pub async fn get_space_usage_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }
    match state.storage.get_space_usage_summary(&space_id) {
        Ok(summary) => (StatusCode::OK, Json(summary)).into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("internal_error", e.to_string(), RetryPolicy::Safe),
        ),
    }
}
