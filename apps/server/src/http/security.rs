use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;

use crate::auth::{AuthService, generate_session_token, sha256_hex};
use crate::http::AppState;
use crate::types::{
    API_VERSION, ApiErrorEnvelope, PRINCIPAL_OWNER, PairRequest, PairResponse, RetryPolicy,
};

pub(crate) async fn api_security_middleware(
    State(state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    if let Err(resp) = check_host(&state.auth, req.headers()) {
        return resp;
    }
    let is_sse = req.uri().path().ends_with("/events");
    let enforce_origin = req.method() != Method::GET && req.method() != Method::HEAD || is_sse;
    if enforce_origin && let Err(resp) = check_origin(&state.auth, req.headers()) {
        return resp;
    }
    if let Err(resp) = check_no_query_creds(req.uri()) {
        return resp;
    }
    next.run(req).await
}

pub(crate) fn error_response(status: StatusCode, envelope: ApiErrorEnvelope) -> Response {
    (status, Json(envelope)).into_response()
}

fn check_host(auth: &AuthService, headers: &HeaderMap) -> Result<(), Response> {
    if !auth.is_allowed_host(headers) {
        return Err(error_response(
            StatusCode::FORBIDDEN,
            ApiErrorEnvelope::new(
                "forbidden_origin",
                "Host header is not an allowed loopback address",
                RetryPolicy::Never,
            ),
        ));
    }
    Ok(())
}

fn check_origin(auth: &AuthService, headers: &HeaderMap) -> Result<(), Response> {
    if !auth.is_allowed_origin(headers) {
        return Err(error_response(
            StatusCode::FORBIDDEN,
            ApiErrorEnvelope::new(
                "forbidden_origin",
                "Origin header is not allowed",
                RetryPolicy::Never,
            ),
        ));
    }
    Ok(())
}

fn check_no_query_creds(uri: &Uri) -> Result<(), Response> {
    if AuthService::has_query_credentials(uri.query()) {
        return Err(error_response(
            StatusCode::UNAUTHORIZED,
            ApiErrorEnvelope::new(
                "unauthorized",
                "Credentials are not allowed in query parameters",
                RetryPolicy::Never,
            ),
        ));
    }
    Ok(())
}

pub(crate) async fn authenticate(
    state: &AppState,
    headers: &HeaderMap,
    uri: &Uri,
    enforce_origin: bool,
) -> Result<String, Response> {
    check_host(&state.auth, headers)?;
    if enforce_origin {
        check_origin(&state.auth, headers)?;
    }
    check_no_query_creds(uri)?;

    if let Some(bearer) = AuthService::extract_bearer(headers) {
        if state.auth.verify_bearer(bearer) {
            return Ok(PRINCIPAL_OWNER.to_string());
        }
        return Err(error_response(
            StatusCode::UNAUTHORIZED,
            ApiErrorEnvelope::new(
                "unauthorized",
                "Invalid bearer credential",
                RetryPolicy::AfterChange,
            ),
        ));
    }

    if let Some(cookie_token) = AuthService::extract_session_cookie(headers) {
        let token_hash = sha256_hex(&cookie_token);
        match state.storage.lookup_auth_session(&token_hash) {
            Ok(Some(principal)) => return Ok(principal),
            Ok(None) => {}
            Err(_) => {
                return Err(error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ApiErrorEnvelope::new(
                        "internal_error",
                        "Failed to validate session",
                        RetryPolicy::Safe,
                    ),
                ));
            }
        }
    }

    Err(error_response(
        StatusCode::UNAUTHORIZED,
        ApiErrorEnvelope::new(
            "unauthorized",
            "Authentication required",
            RetryPolicy::AfterChange,
        )
        .with_repair("Pair this browser via POST /api/v1/auth/pair or supply a bearer key."),
    ))
}

pub(crate) async fn pair_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    uri: Uri,
    Json(req): Json<PairRequest>,
) -> Response {
    if let Err(resp) = check_host(&state.auth, &headers) {
        return resp;
    }
    if let Err(resp) = check_origin(&state.auth, &headers) {
        return resp;
    }
    if let Err(resp) = check_no_query_creds(&uri) {
        return resp;
    }

    if !state.auth.consume_pairing_code(&req.code).await {
        return error_response(
            StatusCode::UNAUTHORIZED,
            ApiErrorEnvelope::new(
                "unauthorized",
                "Pairing code is invalid, expired, or already used",
                RetryPolicy::AfterChange,
            ),
        );
    }

    let raw_token = generate_session_token();
    let token_hash = sha256_hex(&raw_token);
    if state
        .storage
        .create_auth_session(&token_hash, PRINCIPAL_OWNER)
        .is_err()
    {
        return error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new(
                "internal_error",
                "Failed to persist session",
                RetryPolicy::Safe,
            ),
        );
    }

    let body = PairResponse {
        v: API_VERSION,
        authenticated: true,
        principal: PRINCIPAL_OWNER.to_string(),
    };
    let mut resp = (StatusCode::OK, Json(body)).into_response();
    if let Ok(cookie_val) = HeaderValue::from_str(&AuthService::session_cookie_header(&raw_token)) {
        resp.headers_mut().insert(header::SET_COOKIE, cookie_val);
    }
    resp
}
