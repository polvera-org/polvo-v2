use axum::Json;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::auth::{AuthService, generate_session_token, sha256_hex};
use crate::http::{ApiError, AppState};
use crate::types::{API_VERSION, PRINCIPAL_OWNER, PairRequest, PairResponse, RetryPolicy};

/// The user a request is made for. `require_login` adds it to the request.
#[derive(Clone)]
pub(super) struct Principal(pub String);

/// Rejects requests from other sites, and credentials in the URL.
pub(super) async fn check_request_source(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let forbidden = |message| {
        ApiError::new(
            StatusCode::FORBIDDEN,
            "forbidden_origin",
            message,
            RetryPolicy::Never,
        )
    };
    if !state.auth.is_allowed_host(req.headers()) {
        return Err(forbidden("Host header is not an allowed loopback address"));
    }
    let is_sse = req.uri().path().ends_with("/events");
    let enforce_origin = req.method() != Method::GET && req.method() != Method::HEAD || is_sse;
    if enforce_origin && !state.auth.is_allowed_origin(req.headers()) {
        return Err(forbidden("Origin header is not allowed"));
    }
    if AuthService::has_query_credentials(req.uri().query()) {
        return Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "Credentials are not allowed in query parameters",
            RetryPolicy::Never,
        ));
    }
    Ok(next.run(req).await)
}

pub(super) async fn require_login(
    State(state): State<AppState>,
    mut req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let principal = authenticate(&state, req.headers())?;
    req.extensions_mut().insert(Principal(principal));
    Ok(next.run(req).await)
}

fn authenticate(state: &AppState, headers: &HeaderMap) -> Result<String, ApiError> {
    if let Some(bearer) = AuthService::extract_bearer(headers) {
        if state.auth.verify_bearer(bearer) {
            return Ok(PRINCIPAL_OWNER.to_string());
        }
        return Err(unauthorized("Invalid bearer credential"));
    }
    if let Some(cookie_token) = AuthService::extract_session_cookie(headers)
        && let Some(principal) = state
            .storage
            .lookup_auth_session(&sha256_hex(&cookie_token))
            .map_err(|_| ApiError::internal("Failed to validate session"))?
    {
        return Ok(principal);
    }
    Err(unauthorized("Authentication required")
        .with_repair("Pair this browser via POST /api/v1/auth/pair or supply a bearer key."))
}

fn unauthorized(message: &str) -> ApiError {
    ApiError::new(
        StatusCode::UNAUTHORIZED,
        "unauthorized",
        message,
        RetryPolicy::AfterChange,
    )
}

pub(super) async fn pair_handler(
    State(state): State<AppState>,
    Json(req): Json<PairRequest>,
) -> Result<impl IntoResponse, ApiError> {
    if !state.auth.consume_pairing_code(&req.code).await {
        return Err(unauthorized(
            "Pairing code is invalid, expired, or already used",
        ));
    }

    let raw_token = generate_session_token();
    state
        .storage
        .create_auth_session(&sha256_hex(&raw_token), PRINCIPAL_OWNER)
        .map_err(|_| ApiError::internal("Failed to persist session"))?;

    let cookie = AuthService::session_cookie_header(&raw_token);
    let body = PairResponse {
        v: API_VERSION,
        authenticated: true,
        principal: PRINCIPAL_OWNER.to_string(),
    };
    Ok(([(header::SET_COOKIE, cookie)], Json(body)))
}
