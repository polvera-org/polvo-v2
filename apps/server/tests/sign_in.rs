//! The owner's password: first run with the pairing code, sign-in, sign-out, password change,
//! the wait after wrong tries, restarts, reset and the public address.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use http::{HeaderMap, Request, StatusCode, header};
use polvo::auth::{AuthService, parse_public_url, reset_password};
use polvo::http::{AppState, build_router};
use polvo::runtime::ScriptedRuntime;
use polvo::runtime::crab::CrabRuntimeServices;
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;

const LOOPBACK: &str = "127.0.0.1:4141";
const PASSWORD: &str = "correct horse";
/// Longer than the wait after one wrong try.
const AFTER_ONE_WRONG_TRY: Duration = Duration::from_millis(300);

/// Starts Polvo on `data_dir`, as a start of the binary does.
fn start(data_dir: &Path, public_url: Option<&str>) -> Router {
    let auth = AuthService::initialize(data_dir, 4141, false)
        .unwrap()
        .with_public_url(public_url.map(|url| parse_public_url(url).unwrap()));
    let services = CrabRuntimeServices::open(data_dir.to_path_buf()).unwrap();
    let runtime = Arc::new(ScriptedRuntime::new(0));
    build_router(AppState::new(auth, services, runtime, "scripted"))
}

fn pairing_code(data_dir: &Path) -> String {
    std::fs::read_to_string(data_dir.join("pairing-code"))
        .unwrap()
        .trim()
        .to_string()
}

struct Call<'a> {
    method: &'a str,
    uri: &'a str,
    host: &'a str,
    origin: Option<&'a str>,
    cookie: Option<&'a str>,
    forwarded_for: Option<&'a str>,
    body: Option<Value>,
}

impl<'a> Call<'a> {
    fn get(uri: &'a str) -> Self {
        Self {
            method: "GET",
            uri,
            host: LOOPBACK,
            origin: None,
            cookie: None,
            forwarded_for: None,
            body: None,
        }
    }

    fn post(uri: &'a str, body: Value) -> Self {
        Self {
            method: "POST",
            uri,
            host: LOOPBACK,
            origin: Some("http://127.0.0.1:4141"),
            cookie: None,
            forwarded_for: None,
            body: Some(body),
        }
    }

    fn cookie(mut self, cookie: &'a str) -> Self {
        self.cookie = Some(cookie);
        self
    }

    /// The client address, as the proxy reports it.
    fn from(mut self, client: &'a str) -> Self {
        self.forwarded_for = Some(client);
        self
    }

    fn at(mut self, host: &'a str, origin: Option<&'a str>) -> Self {
        self.host = host;
        self.origin = origin;
        self
    }

    async fn send(self, app: &Router) -> (StatusCode, HeaderMap, Value) {
        let mut req = Request::builder()
            .method(self.method)
            .uri(self.uri)
            .header(header::HOST, self.host);
        if let Some(origin) = self.origin {
            req = req.header(header::ORIGIN, origin);
        }
        if let Some(cookie) = self.cookie {
            req = req.header(header::COOKIE, cookie);
        }
        if let Some(client) = self.forwarded_for {
            req = req.header("x-forwarded-for", client);
        }
        let body = match self.body {
            Some(json) => {
                req = req.header(header::CONTENT_TYPE, "application/json");
                Body::from(json.to_string())
            }
            None => Body::empty(),
        };
        let res = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let bytes = axum::body::to_bytes(res.into_body(), 1 << 20)
            .await
            .unwrap();
        let body = serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| String::from_utf8_lossy(&bytes).into());
        (status, headers, body)
    }
}

fn set_cookie(headers: &HeaderMap) -> String {
    headers
        .get(header::SET_COOKIE)
        .expect("a Set-Cookie header")
        .to_str()
        .unwrap()
        .to_string()
}

/// The `name=value` part of a Set-Cookie header, as a browser sends it back.
fn cookie_of(headers: &HeaderMap) -> String {
    set_cookie(headers).split(';').next().unwrap().to_string()
}

fn error_code(body: &Value) -> &str {
    body["error"]["code"].as_str().unwrap_or_default()
}

async fn status_of(app: &Router, cookie: &str) -> StatusCode {
    Call::get("/api/v1/health").cookie(cookie).send(app).await.0
}

async fn set_up(app: &Router, data_dir: &Path) -> String {
    let body = json!({ "code": pairing_code(data_dir), "password": PASSWORD });
    let (status, headers, _) = Call::post("/api/v1/auth/setup", body).send(app).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    cookie_of(&headers)
}

async fn sign_in(app: &Router, password: &str) -> (StatusCode, HeaderMap, Value) {
    Call::post("/api/v1/auth/sign-in", json!({ "password": password }))
        .send(app)
        .await
}

#[tokio::test]
async fn the_first_run_needs_the_pairing_code_and_sets_the_password() {
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let app = start(data, None);

    let (status, _, body) = Call::get("/api/v1/auth").send(&app).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "v": 1, "password_set": false }));
    let (status, _, body) = Call::get("/api/v1/health").send(&app).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error_code(&body), "unauthorized");
    let (_, _, body) = sign_in(&app, PASSWORD).await;
    assert_eq!(error_code(&body), "no_password");

    let short = json!({ "code": pairing_code(data), "password": "short" });
    let (status, _, body) = Call::post("/api/v1/auth/setup", short).send(&app).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error_code(&body), "weak_password");

    let wrong = json!({ "code": "0000-0000-0000", "password": PASSWORD });
    let (status, _, body) = Call::post("/api/v1/auth/setup", wrong).send(&app).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error_code(&body), "wrong_pairing_code");
    // A wrong code does not hold up the right one, so a flood of wrong tries cannot block it.

    let code = pairing_code(data);
    let body = json!({ "code": code, "password": PASSWORD });
    let (status, headers, _) = Call::post("/api/v1/auth/setup", body.clone())
        .send(&app)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let cookie = set_cookie(&headers);
    for part in ["polvo_session=", "HttpOnly", "SameSite=Strict", "Path=/"] {
        assert!(cookie.contains(part), "{cookie}");
    }
    assert!(cookie.contains("Max-Age=2592000"), "30 days: {cookie}");
    assert!(
        !cookie.contains("Secure"),
        "plain http on loopback: {cookie}"
    );

    let (status, _, health) = Call::get("/api/v1/health")
        .cookie(&cookie_of(&headers))
        .send(&app)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!health.to_string().contains("/Users"));

    // The code is spent: it is gone from disk and the route refuses.
    assert!(!data.join("pairing-code").exists());
    let (status, _, err) = Call::post("/api/v1/auth/setup", body).send(&app).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error_code(&err), "password_set");
    let (_, _, body) = Call::get("/api/v1/auth").send(&app).await;
    assert_eq!(body["password_set"], true);

    // Only the hash is kept, in a file that only this user can read.
    let stored = std::fs::read_to_string(data.join("password-hash")).unwrap();
    assert!(stored.starts_with("$argon2"), "{stored}");
    assert!(!stored.contains(PASSWORD));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(data.join("password-hash"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[tokio::test]
async fn sign_in_waits_longer_after_each_wrong_password_and_sign_out_ends_the_session() {
    let tmp = TempDir::new().unwrap();
    let app = start(tmp.path(), None);
    set_up(&app, tmp.path()).await;

    let (status, _, body) = sign_in(&app, "wrong password").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error_code(&body), "wrong_password");
    // Even the right password waits.
    let (status, _, body) = sign_in(&app, PASSWORD).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(error_code(&body), "too_many_attempts");

    tokio::time::sleep(AFTER_ONE_WRONG_TRY).await;
    let (status, headers, _) = sign_in(&app, PASSWORD).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let session = cookie_of(&headers);
    assert_eq!(status_of(&app, &session).await, StatusCode::OK);

    // The right password started the count again; two wrong ones wait twice as long.
    assert_eq!(sign_in(&app, "wrong").await.0, StatusCode::UNAUTHORIZED);
    tokio::time::sleep(AFTER_ONE_WRONG_TRY).await;
    assert_eq!(sign_in(&app, "wrong").await.0, StatusCode::UNAUTHORIZED);
    tokio::time::sleep(AFTER_ONE_WRONG_TRY).await;
    assert_eq!(
        sign_in(&app, PASSWORD).await.0,
        StatusCode::TOO_MANY_REQUESTS
    );
    tokio::time::sleep(AFTER_ONE_WRONG_TRY).await;

    let (status, headers, _) = Call::post("/api/v1/auth/sign-out", json!({}))
        .cookie(&session)
        .send(&app)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(set_cookie(&headers).contains("Max-Age=0"));
    assert_eq!(status_of(&app, &session).await, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn parallel_wrong_tries_wait_for_each_other() {
    let tmp = TempDir::new().unwrap();
    let app = start(tmp.path(), None);
    set_up(&app, tmp.path()).await;

    let tries = (0..5).map(|_| {
        let app = app.clone();
        tokio::spawn(async move { sign_in(&app, "wrong").await.0 })
    });
    let mut statuses = Vec::new();
    for status in futures_util::future::join_all(tries).await {
        statuses.push(status.unwrap());
    }
    let checked = statuses
        .iter()
        .filter(|s| **s == StatusCode::UNAUTHORIZED)
        .count();
    assert_eq!(checked, 1, "{statuses:?}");
}

#[tokio::test]
async fn changing_the_password_needs_the_current_one_and_ends_other_sessions() {
    let tmp = TempDir::new().unwrap();
    let app = start(tmp.path(), None);
    let this = set_up(&app, tmp.path()).await;
    let (_, headers, _) = sign_in(&app, PASSWORD).await;
    let other = cookie_of(&headers);

    let change =
        |current: &str, new: &str| json!({ "current_password": current, "new_password": new });
    let (status, _, body) = Call::post("/api/v1/auth/password", change("wrong", "new password"))
        .cookie(&this)
        .send(&app)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error_code(&body), "wrong_password");
    tokio::time::sleep(AFTER_ONE_WRONG_TRY).await;
    let (status, _, body) = Call::post("/api/v1/auth/password", change(PASSWORD, "short"))
        .cookie(&this)
        .send(&app)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error_code(&body), "weak_password");
    assert_eq!(status_of(&app, &other).await, StatusCode::OK);

    let (status, _, _) = Call::post("/api/v1/auth/password", change(PASSWORD, "new password"))
        .cookie(&this)
        .send(&app)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(status_of(&app, &this).await, StatusCode::OK);
    assert_eq!(status_of(&app, &other).await, StatusCode::UNAUTHORIZED);

    assert_eq!(sign_in(&app, PASSWORD).await.0, StatusCode::UNAUTHORIZED);
    tokio::time::sleep(AFTER_ONE_WRONG_TRY).await;
    assert_eq!(
        sign_in(&app, "new password").await.0,
        StatusCode::NO_CONTENT
    );
}

#[tokio::test]
async fn a_restart_keeps_sessions_and_a_reset_ends_them_with_a_new_code() {
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let app = start(data, None);
    let session = set_up(&app, data).await;
    let install_key = std::fs::read_to_string(data.join("install.key")).unwrap();
    drop(app);

    let app = start(data, None);
    assert_eq!(status_of(&app, &session).await, StatusCode::OK);
    assert!(!data.join("pairing-code").exists());
    drop(app);

    assert!(reset_password(data).unwrap());
    assert!(!reset_password(data).unwrap());
    let app = start(data, None);
    assert_eq!(status_of(&app, &session).await, StatusCode::UNAUTHORIZED);
    let (_, _, body) = Call::get("/api/v1/auth").send(&app).await;
    assert_eq!(body["password_set"], false);
    let session = set_up(&app, data).await;
    assert_eq!(status_of(&app, &session).await, StatusCode::OK);
    // The install key of scripts stays the same.
    assert_eq!(
        std::fs::read_to_string(data.join("install.key")).unwrap(),
        install_key
    );
}

#[test]
fn reset_password_command_deletes_the_password() {
    let tmp = TempDir::new().unwrap();
    std::fs::write(tmp.path().join("password-hash"), "$argon2id$x\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_polvo"))
        .arg("reset-password")
        .arg("--data-dir")
        .arg(tmp.path())
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(!tmp.path().join("password-hash").exists());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Restart Polvo"), "{stdout}");
}

#[tokio::test]
async fn the_public_address_passes_the_host_and_origin_checks_and_secures_the_cookie() {
    let tmp = TempDir::new().unwrap();
    let public = "https://polvo.example.com";
    let app = start(tmp.path(), Some(public));

    let (status, _, _) = Call::get("/api/v1/auth")
        .at("polvo.example.com", None)
        .send(&app)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = Call::get("/api/v1/auth")
        .at("other.example.com", None)
        .send(&app)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let body = json!({ "code": pairing_code(tmp.path()), "password": PASSWORD });
    let (status, _, _) = Call::post("/api/v1/auth/setup", body.clone())
        .at("polvo.example.com", Some("http://polvo.example.com"))
        .send(&app)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "http is another origin");
    let (status, headers, _) = Call::post("/api/v1/auth/setup", body)
        .at("polvo.example.com", Some(public))
        .send(&app)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(set_cookie(&headers).contains("; Secure"));

    // Loopback still works, for an SSH tunnel.
    let session = cookie_of(&headers);
    assert_eq!(status_of(&app, &session).await, StatusCode::OK);
}

#[tokio::test]
async fn without_a_public_address_only_loopback_is_accepted() {
    let tmp = TempDir::new().unwrap();
    let app = start(tmp.path(), None);
    let (status, _, body) = Call::get("/api/v1/auth")
        .at("polvo.example.com", None)
        .send(&app)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(error_code(&body), "forbidden_origin");
}

#[tokio::test]
async fn behind_the_proxy_wrong_passwords_slow_only_the_client_that_sent_them() {
    let tmp = TempDir::new().unwrap();
    let public = "https://polvo.example.com";
    let app = start(tmp.path(), Some(public));
    let body = json!({ "code": pairing_code(tmp.path()), "password": PASSWORD });
    let (status, _, _) = Call::post("/api/v1/auth/setup", body)
        .at("polvo.example.com", Some(public))
        .send(&app)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let try_from = |client: &'static str, password: &'static str| {
        Call::post("/api/v1/auth/sign-in", json!({ "password": password }))
            .at("polvo.example.com", Some(public))
            .from(client)
    };
    // A forged first entry does not change who the proxy says is asking.
    let attacker = "10.0.0.1, 203.0.113.9";
    assert_eq!(
        try_from(attacker, "wrong").send(&app).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        try_from("10.0.0.1, 203.0.113.9", PASSWORD)
            .send(&app)
            .await
            .0,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(
        try_from("10.0.0.2, 203.0.113.9", PASSWORD)
            .send(&app)
            .await
            .0,
        StatusCode::TOO_MANY_REQUESTS
    );
    // The owner, at another address, signs in at once.
    assert_eq!(
        try_from("198.51.100.7", PASSWORD).send(&app).await.0,
        StatusCode::NO_CONTENT
    );
}
