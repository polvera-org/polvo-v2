//! A sign-in answers at once and says which step it is on. `docker` here is
//! `fixtures/fake_docker.sh`: a two-second install, then a login that prints its page.

mod support;

use std::os::unix::fs::PermissionsExt;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use http::StatusCode;
use polvo::oauth::{OAuthSessionView, OAuthStep};
use serde_json::{Value, json};
use support::Server;

/// Puts the fake `docker`, and an `open` that opens nothing, first on PATH, for the whole process.
fn fake_tools() {
    static BIN: OnceLock<tempfile::TempDir> = OnceLock::new();
    BIN.get_or_init(|| {
        let bin = tempfile::tempdir().unwrap();
        let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fake_docker.sh");
        std::os::unix::fs::symlink(fixture, bin.path().join("docker")).unwrap();
        for name in ["open", "xdg-open"] {
            let path = bin.path().join(name);
            std::fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path = format!("{}:/usr/bin:/bin", bin.path().display());
        // SAFETY: set once, before this process starts any sign-in.
        unsafe {
            std::env::set_var("PATH", path);
            std::env::set_var("HOME", bin.path());
        }
        bin
    });
}

async fn start(server: &Server) -> Value {
    let (status, body) = server
        .http(
            "POST",
            "/api/v1/credentials/oauth/start",
            Some(json!({ "provider": "claude", "alias": "Claude" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["session"].clone()
}

async fn wait_until(server: &Server, id: &str, done: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let (_, body) = server
            .http("GET", &format!("/api/v1/credentials/oauth/{id}"), None)
            .await;
        let session = body["session"].clone();
        if done(&session) {
            return session;
        }
        assert!(Instant::now() < deadline, "the sign-in stayed at {session}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[test]
fn the_contract_example_of_a_sign_in_deserializes() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../contracts/v1/examples/oauth.session.json"
    );
    let body: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let session: OAuthSessionView = serde_json::from_value(body["session"].clone()).unwrap();
    assert_eq!(session.step, OAuthStep::Waiting);
}

#[tokio::test]
async fn a_sign_in_answers_before_the_install_and_then_shows_its_page() {
    fake_tools();
    let server = Server::new(0);

    let asked = Instant::now();
    let session = start(&server).await;
    assert!(
        asked.elapsed() < Duration::from_secs(1),
        "start waited for the install"
    );
    assert_eq!(session["status"], "pending");
    assert_eq!(session["step"], "installing");
    assert!(session["url"].is_null());

    let id = session["id"].as_str().unwrap();
    let session = wait_until(&server, id, |s| s["step"] == "waiting").await;
    assert_eq!(session["status"], "pending");
    assert_eq!(session["url"], "https://claude.example/login");

    // Installed once: the next sign-in goes straight to its page.
    let session = start(&server).await;
    assert_eq!(session["step"], "starting");
}

#[tokio::test]
async fn a_failed_install_ends_the_sign_in_with_its_error() {
    fake_tools();
    let server = Server::new(0);
    let data_dir = server.tmp.path().join("data");
    std::fs::write(data_dir.join("fail-install"), "").unwrap();

    let session = start(&server).await;
    let id = session["id"].as_str().unwrap();
    let session = wait_until(&server, id, |s| s["status"] != "pending").await;
    assert_eq!(session["status"], "failed");
    let error = session["error"].as_str().unwrap();
    assert!(error.contains("could not resolve host"), "{error}");
}
