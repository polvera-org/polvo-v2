use axum::Json;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use chrono::{Duration, Utc};

use crate::auth::{
    Attempt, AuthService, MIN_PASSWORD_CHARS, SESSION_DAYS, generate_token, sha256_hex,
};
use crate::http::helpers::blocking;
use crate::http::{ApiError, ApiResult, AppState};
use crate::types::{
    API_VERSION, AuthStatus, ChangePasswordRequest, PRINCIPAL_OWNER, RetryPolicy, SetupRequest,
    SignInRequest,
};

/// The user a request is made for. `require_login` adds it to the request.
#[derive(Clone)]
pub(super) struct Principal(pub String);

/// Rejects requests from other sites, and credentials in the URL.
pub(super) async fn check_request_source(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    match check_source(&state, &req) {
        Ok(()) => Ok(next.run(req).await),
        // `git` shows it to its user.
        Err(refusal) if is_for_git(&req) => Ok(refusal.into_plain_text()),
        Err(refusal) => Err(refusal),
    }
}

fn is_for_git(req: &Request) -> bool {
    req.uri().path().starts_with("/git/")
}

fn check_source(state: &AppState, req: &Request) -> Result<(), ApiError> {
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
    // A browser may keep the password of a `/git/` address and send it for another site.
    let read_too = req.uri().path().ends_with("/events") || is_for_git(req);
    let enforce_origin = req.method() != Method::GET && req.method() != Method::HEAD || read_too;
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
    Ok(())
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

pub(super) fn authenticate(state: &AppState, headers: &HeaderMap) -> Result<String, ApiError> {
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
        .with_repair("Sign in with the owner password, or supply a bearer key."))
}

fn unauthorized(message: &str) -> ApiError {
    ApiError::new(
        StatusCode::UNAUTHORIZED,
        "unauthorized",
        message,
        RetryPolicy::AfterChange,
    )
}

/// Says if Polvo has a password yet. It needs no login, so the page knows which form to show.
pub(super) async fn auth_status_handler(State(state): State<AppState>) -> ApiResult<AuthStatus> {
    Ok(Json(AuthStatus {
        v: API_VERSION,
        password_set: state.auth.password_set(),
    }))
}

/// The first sign-in: the pairing code claims Polvo and sets the owner's password.
/// It does not wait after wrong codes, so wrong passwords sent to sign-in cannot block it.
/// The code has 48 random bits, too many to guess.
pub(super) async fn setup_handler(
    State(state): State<AppState>,
    Json(req): Json<SetupRequest>,
) -> Result<Response, ApiError> {
    if state.auth.password_set() {
        return Err(ApiError::conflict(
            "password_set",
            "Polvo already has a password. Sign in with it.",
        ));
    }
    check_new_password(&req.password)?;
    if !state.auth.is_pairing_code(&req.code) {
        return Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "wrong_pairing_code",
            "Use the code that the server printed at its last start.",
            RetryPolicy::AfterChange,
        ));
    }
    let auth = state.auth.clone();
    blocking(move || {
        auth.set_password(&req.password)
            .map_err(|_| ApiError::internal("Failed to save the password"))
    })
    .await?;
    start_session(&state)
}

pub(super) async fn sign_in_handler(
    State(state): State<AppState>,
    Json(req): Json<SignInRequest>,
) -> Result<Response, ApiError> {
    if !state.auth.password_set() {
        return Err(ApiError::conflict(
            "no_password",
            "Polvo has no password yet. Enter the pairing code that the server printed and choose one.",
        ));
    }
    let auth = state.auth.clone();
    let attempt = state
        .auth
        .attempt(move || Ok(auth.verify_password(&req.password)?.then_some(()).ok_or(())))
        .await;
    accepted(attempt, |()| {
        (
            "wrong_password",
            "Try again. If it is lost, run polvo reset-password on the server.",
        )
    })?;
    start_session(&state)
}

/// Ends the session of this browser.
pub(super) async fn sign_out_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    if let Some(token) = AuthService::extract_session_cookie(&headers) {
        state
            .storage
            .end_auth_session(&sha256_hex(&token))
            .map_err(|_| ApiError::internal("Failed to end the session"))?;
    }
    let cookie = state.auth.session_cookie_header("");
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response())
}

/// Changes the password with the current one, and ends every other session and every code of an arm.
pub(super) async fn change_password_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ChangePasswordRequest>,
) -> Result<StatusCode, ApiError> {
    check_new_password(&req.new_password)?;
    let auth = state.auth.clone();
    let attempt = state
        .auth
        .attempt(move || {
            if !auth.verify_password(&req.current_password)? {
                return Ok(Err(()));
            }
            auth.set_password(&req.new_password)?;
            Ok(Ok(()))
        })
        .await;
    accepted(attempt, |()| {
        ("wrong_password", "The current password is wrong.")
    })?;
    let keep = AuthService::extract_session_cookie(&headers).map(|token| sha256_hex(&token));
    state
        .storage
        .end_auth_sessions(keep.as_deref())
        .map_err(|_| ApiError::internal("Failed to end the other sessions"))?;
    state.join_codes.end_all();
    Ok(StatusCode::NO_CONTENT)
}

fn check_new_password(password: &str) -> Result<(), ApiError> {
    if password.chars().count() < MIN_PASSWORD_CHARS {
        return Err(ApiError::fixable(
            "weak_password",
            format!("A password needs at least {MIN_PASSWORD_CHARS} characters."),
        ));
    }
    Ok(())
}

/// Turns a try that was not accepted into the answer. `refusal` gives the code and the message.
pub(super) fn accepted<W>(
    attempt: anyhow::Result<Attempt<W>>,
    refusal: impl FnOnce(W) -> (&'static str, &'static str),
) -> Result<(), ApiError> {
    match attempt {
        Ok(Attempt::Accepted) => Ok(()),
        Ok(Attempt::Wrong(wrong)) => {
            let (code, message) = refusal(wrong);
            Err(ApiError::new(
                StatusCode::UNAUTHORIZED,
                code,
                message,
                RetryPolicy::AfterChange,
            ))
        }
        Ok(Attempt::TooSoon(wait)) => Err(ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_attempts",
            format!("Wait {} s and try again.", wait.as_secs_f64().ceil()),
            RetryPolicy::Safe,
        )),
        Err(err) => {
            tracing::error!(error = %err, "the check of a password or a code failed");
            Err(ApiError::internal("Polvo could not check it. Try again."))
        }
    }
}

fn start_session(state: &AppState) -> Result<Response, ApiError> {
    let raw_token = generate_token();
    state
        .storage
        .create_auth_session(
            &sha256_hex(&raw_token),
            PRINCIPAL_OWNER,
            Utc::now() + Duration::days(SESSION_DAYS),
        )
        .map_err(|_| ApiError::internal("Failed to persist session"))?;
    let cookie = state.auth.session_cookie_header(&raw_token);
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response())
}
