use anyhow::{Context, bail};
use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::http::{ApiError, ApiResult, AppState};
use crate::runtime::crab::is_reserved_variable;
use crate::runtime::providers::{
    ALLOWLISTED_STORED_PROVIDERS, check_provider, is_harness_provider, list_provider_models,
};
use crate::types::{
    API_VERSION, CheckProviderAccountRequest, ProviderAccountInfo, RetryPolicy,
    ServiceCredentialInfo, SpaceGitAuthInfo, SpaceId, UpdateProviderAccountRequest,
    UpsertProviderAccountRequest, UpsertServiceCredentialRequest, UpsertSpaceGitAuthRequest,
    variable_name,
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

/// Changes the monthly fee or the models of an account, without signing in again.
pub async fn update_provider_account_handler(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<UpdateProviderAccountRequest>,
) -> ApiResult<Value> {
    if req.monthly_fee_cents.is_some_and(|fee| fee < 0) {
        return Err(ApiError::invalid(
            "invalid_fee",
            "The monthly fee cannot be negative",
        ));
    }
    let account = find_provider_account(&state, &id)?;
    let models = req
        .models
        .map(|models| clean_models(&account.provider, models))
        .transpose()?;
    state
        .storage
        .update_provider_account(&id, req.monthly_fee_cents, models.as_deref())
        .map_err(ApiError::internal)?;
    Ok(Json(json!({ "v": API_VERSION, "updated": id })))
}

/// Trimmed, without blanks or repeats, and never empty: an account offers at least one model.
fn clean_models(provider: &str, models: Vec<String>) -> Result<Vec<String>, ApiError> {
    if is_harness_provider(provider) {
        return Err(ApiError::invalid(
            "fixed_models",
            "A coding agent login offers its own models",
        ));
    }
    let mut clean: Vec<String> = Vec::new();
    for model in models {
        let model = model.trim();
        if !model.is_empty() && !clean.iter().any(|m| m == model) {
            clean.push(model.to_string());
        }
    }
    if clean.is_empty() {
        return Err(ApiError::fixable(
            "no_models",
            "Keep at least one model for this account",
        ));
    }
    Ok(clean)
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

/// Checks that an account answers, with one small request. The scripted runtime calls no model,
/// so there every account passes.
pub async fn check_provider_account_handler(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<CheckProviderAccountRequest>,
) -> Result<StatusCode, ApiError> {
    let account = find_provider_account(&state, &id)?;
    if state.runtime_mode == "scripted" {
        return Ok(StatusCode::NO_CONTENT);
    }
    let (provider, secret) = provider_account_secret(&state, &account)?;
    check_provider(&provider, &secret, req.model.as_deref().unwrap_or(""))
        .await
        .map_err(|err| ApiError::fixable("provider_check_failed", format!("{err:#}")))?;
    Ok(StatusCode::NO_CONTENT)
}

/// The models the provider offers this account, read live with its key.
pub async fn list_available_models_handler(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    let account = find_provider_account(&state, &id)?;
    if is_harness_provider(&account.provider) {
        return Err(ApiError::invalid(
            "fixed_models",
            "A coding agent login offers its own models",
        ));
    }
    let (provider, secret) = provider_account_secret(&state, &account)?;
    let models = list_provider_models(&provider, &secret)
        .await
        .map_err(|err| {
            ApiError::new(
                StatusCode::BAD_GATEWAY,
                "model_list_failed",
                format!("Could not load the provider's models: {err:#}"),
                RetryPolicy::Safe,
            )
        })?;
    Ok(Json(json!({ "v": API_VERSION, "models": models })))
}

fn find_provider_account(state: &AppState, id: &str) -> Result<ProviderAccountInfo, ApiError> {
    state
        .storage
        .list_provider_accounts()
        .map_err(ApiError::internal)?
        .into_iter()
        .find(|account| account.id == id)
        .ok_or_else(|| ApiError::not_found("not_found", "Provider account not found"))
}

/// The provider and the decrypted secret of an account.
fn provider_account_secret(
    state: &AppState,
    account: &ProviderAccountInfo,
) -> Result<(String, String), ApiError> {
    // The runtime finds an account by its alias, so this does too.
    let stored = state
        .storage
        .get_provider_account_secret(Some(&account.alias))
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("not_found", "Provider account not found"))?;
    let secret = state
        .secrets
        .decrypt(&stored.encrypted_secret)
        .map_err(|_| ApiError::internal("Failed to read the account's secret"))?;
    Ok((stored.provider, secret))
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
    let origin = validate_origin(&req.upstream_origin)
        .map_err(|e| ApiError::fixable("invalid_origin", e))?;
    if !matches!(req.scheme.as_str(), "bearer" | "api_key_header" | "basic") {
        return Err(ApiError::invalid(
            "invalid_scheme",
            "scheme must be bearer, api_key_header, or basic",
        ));
    }
    require_alias_and_secret(&req.alias, &req.secret)?;
    require_free_variable(&state, &space_id, req.alias.trim())?;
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
    let deleted = state
        .storage
        .delete_service_credential(&space_id, &id)
        .map_err(ApiError::internal)?;
    if !deleted {
        return Err(ApiError::not_found(
            "not_found",
            "Service credential not found",
        ));
    }
    Ok(Json(json!({ "v": API_VERSION, "deleted": id })))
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
    let host = req.provider_host.trim().trim_start_matches("https://");
    let origin = validate_origin(&format!("https://{host}"))
        .map_err(|e| ApiError::fixable("invalid_git_auth", e))?;
    let encrypted = encrypt(&state, &req.token)?;
    let info = state
        .storage
        .upsert_space_git_auth(
            &space_id,
            origin.trim_start_matches("https://"),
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
    Ok(Json(json!({ "v": API_VERSION, "disconnected": true })))
}

/// The agent is told to send the secret to this origin, so it must be one, and encrypted on the way.
fn validate_origin(origin: &str) -> anyhow::Result<String> {
    let parsed = url::Url::parse(origin.trim()).context("invalid upstream_origin URL")?;
    let host = parsed
        .host_str()
        .context("upstream_origin must include a host")?;
    let is_loopback_http =
        parsed.scheme() == "http" && (host == "127.0.0.1" || host == "localhost");
    if parsed.scheme() != "https" && !is_loopback_http {
        bail!("upstream_origin must use https:// (or loopback http:// for local testing)");
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        bail!("upstream_origin must not contain embedded credentials");
    }
    if parsed.path() != "/" && !parsed.path().is_empty() {
        bail!("upstream_origin must be an origin without a path");
    }
    let port = parsed.port().map(|p| format!(":{p}")).unwrap_or_default();
    Ok(format!("{}://{host}{port}", parsed.scheme()))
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

/// Two secrets cannot be in one variable. The agent would not get the second one.
fn require_free_variable(
    state: &AppState,
    space_id: &SpaceId,
    alias: &str,
) -> Result<(), ApiError> {
    let name = variable_name(alias);
    let others = state
        .storage
        .list_service_credentials(space_id)
        .map_err(ApiError::internal)?;
    let user = if is_reserved_variable(&name) {
        "Polvo".to_string()
    } else if let Some(other) = others
        .iter()
        .find(|c| c.alias != alias && c.variable == name)
    {
        format!("the credential '{}'", other.alias)
    } else {
        return Ok(());
    };
    Err(ApiError::fixable(
        "variable_in_use",
        format!(
            "The name '{alias}' gives the variable {name}, which {user} uses. Choose another name."
        ),
    ))
}

fn encrypt(state: &AppState, secret: &str) -> Result<String, ApiError> {
    state
        .secrets
        .encrypt(secret.trim())
        .map_err(|e| ApiError::failed("encryption_failed", e))
}
