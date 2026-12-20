use axum::Json;
use axum::extract::{Path, State};
use serde_json::{Value, json};

use crate::broker::CredentialBroker;
use crate::http::{ApiError, ApiResult, AppState};
use crate::runtime::providers::ALLOWLISTED_STORED_PROVIDERS;
use crate::types::{
    API_VERSION, ProviderAccountInfo, ServiceCredentialInfo, SpaceGitAuthInfo, SpaceId,
    UpsertProviderAccountRequest, UpsertServiceCredentialRequest, UpsertSpaceGitAuthRequest,
};

pub async fn list_provider_accounts_handler(State(state): State<AppState>) -> ApiResult<Value> {
    let accounts = state
        .storage
        .list_provider_accounts()
        .map_err(ApiError::internal)?;
    Ok(Json(json!({ "v": API_VERSION, "accounts": accounts })))
}

pub async fn upsert_provider_account_handler(
    State(state): State<AppState>,
    Json(req): Json<UpsertProviderAccountRequest>,
) -> ApiResult<ProviderAccountInfo> {
    if !ALLOWLISTED_STORED_PROVIDERS.contains(&req.provider.as_str()) {
        return Err(ApiError::invalid(
            "unsupported_provider",
            format!("Unsupported provider '{}'", req.provider),
        ));
    }
    require_alias_and_secret(&req.alias, &req.secret)?;
    let encrypted = encrypt(&state, &req.secret)?;
    let account = state
        .storage
        .upsert_provider_account(
            &req.provider,
            req.alias.trim(),
            &encrypted,
            req.billing_space_id.as_ref(),
            req.monthly_fee_cents,
            req.currency.as_deref().unwrap_or("USD"),
            req.billing_month.as_deref(),
        )
        .map_err(ApiError::internal)?;
    Ok(Json(account))
}

pub async fn delete_provider_account_handler(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    let deleted = state
        .storage
        .delete_provider_account(&id)
        .map_err(ApiError::internal)?;
    if !deleted {
        return Err(ApiError::not_found(
            "not_found",
            "Provider account not found",
        ));
    }
    Ok(Json(json!({ "v": API_VERSION, "deleted": id })))
}

pub async fn list_service_credentials_handler(
    State(state): State<AppState>,
    Path(space_id): Path<SpaceId>,
) -> ApiResult<Value> {
    let credentials = state
        .storage
        .list_service_credentials(&space_id)
        .map_err(ApiError::internal)?;
    Ok(Json(
        json!({ "v": API_VERSION, "credentials": credentials }),
    ))
}

pub async fn upsert_service_credential_handler(
    State(state): State<AppState>,
    Path(space_id): Path<SpaceId>,
    Json(req): Json<UpsertServiceCredentialRequest>,
) -> ApiResult<ServiceCredentialInfo> {
    let origin = CredentialBroker::validate_upstream_origin(&req.upstream_origin)
        .map_err(|e| ApiError::fixable("invalid_origin", e))?;
    if !matches!(req.scheme.as_str(), "bearer" | "api_key_header" | "basic") {
        return Err(ApiError::invalid(
            "invalid_scheme",
            "scheme must be bearer, api_key_header, or basic",
        ));
    }
    require_alias_and_secret(&req.alias, &req.secret)?;
    let encrypted = encrypt(&state, &req.secret)?;
    let credential = state
        .storage
        .upsert_service_credential(
            &space_id,
            req.alias.trim(),
            &origin,
            &req.scheme,
            req.header_name.as_deref().unwrap_or("Authorization"),
            &encrypted,
        )
        .map_err(ApiError::internal)?;
    Ok(Json(credential))
}

pub async fn delete_service_credential_handler(
    State(state): State<AppState>,
    Path((space_id, id)): Path<(SpaceId, String)>,
) -> ApiResult<Value> {
    let alias = state
        .storage
        .delete_service_credential(&space_id, &id)
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("not_found", "Service credential not found"))?;
    // A running sandbox loses access right away.
    if let Some(broker) = &state.broker {
        broker.revoke_credential(&space_id, &alias).await;
    }
    Ok(Json(
        json!({ "v": API_VERSION, "deleted": id, "revoked_alias": alias }),
    ))
}

pub async fn get_space_git_auth_handler(
    State(state): State<AppState>,
    Path(space_id): Path<SpaceId>,
) -> ApiResult<SpaceGitAuthInfo> {
    let info = state
        .storage
        .get_space_git_auth(&space_id)
        .map_err(ApiError::internal)?;
    Ok(Json(info))
}

pub async fn upsert_space_git_auth_handler(
    State(state): State<AppState>,
    Path(space_id): Path<SpaceId>,
    Json(req): Json<UpsertSpaceGitAuthRequest>,
) -> ApiResult<SpaceGitAuthInfo> {
    if req.provider_host.trim().is_empty() || req.token.trim().is_empty() {
        return Err(ApiError::fixable(
            "invalid_git_auth",
            "provider_host and token are required",
        ));
    }
    let encrypted = encrypt(&state, &req.token)?;
    let info = state
        .storage
        .upsert_space_git_auth(
            &space_id,
            req.provider_host.trim(),
            req.username.as_deref().unwrap_or("x-access-token"),
            &encrypted,
        )
        .map_err(ApiError::internal)?;
    Ok(Json(info))
}

pub async fn delete_space_git_auth_handler(
    State(state): State<AppState>,
    Path(space_id): Path<SpaceId>,
) -> ApiResult<Value> {
    let _ = state.storage.delete_space_git_auth(&space_id);
    if let Some(broker) = &state.broker {
        broker.revoke_credential(&space_id, "__space_git__").await;
    }
    Ok(Json(json!({ "v": API_VERSION, "disconnected": true })))
}

fn require_alias_and_secret(alias: &str, secret: &str) -> Result<(), ApiError> {
    if alias.trim().is_empty() || secret.trim().is_empty() {
        return Err(ApiError::fixable(
            "invalid_credential",
            "Both alias and secret are required",
        ));
    }
    Ok(())
}

fn encrypt(state: &AppState, secret: &str) -> Result<String, ApiError> {
    state
        .secrets
        .encrypt(secret.trim())
        .map_err(|e| ApiError::failed("encryption_failed", e))
}
