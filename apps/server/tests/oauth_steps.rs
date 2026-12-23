//! A sign-in answers at once and says which step it is on. The sandbox here is
//! `fixtures/fake_sandbox.sh`: a one-second install, then a login that prints its page.

mod support;

use std::time::{Duration, Instant};

use http::StatusCode;
use polvo::oauth::{OAuthSessionView, OAuthStep};
use serde_json::{Value, json};
use support::Server;

fn fake_sandbox() {
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/fake_sandbox.sh"
    );
    // SAFETY: every test of this process sets the same value.
    unsafe { std::env::set_var("POLVO_SANDBOX_COMMAND", fixture) };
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

/// Long, because one install at a time runs in this process: a test first waits for the installs
/// of the others.
const LIMIT: Duration = Duration::from_secs(60);

async fn wait_until(server: &Server, id: &str, done: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + LIMIT;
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
    fake_sandbox();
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
    fake_sandbox();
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

/// What runs for the sign-ins of this server, by `fixtures/fake_sandbox.sh`.
fn running(server: &Server) -> Vec<String> {
    let dir = server.tmp.path().join("data").join("running");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| {
            let pid = name.split('-').next_back().unwrap();
            let alive = std::process::Command::new("kill")
                .args(["-0", pid])
                .output();
            alive.unwrap().status.success()
        })
        .collect()
}

/// Waits, without letting a paused clock move, until `count` programs run for `server`.
async fn until_running(server: &Server, count: usize) {
    let deadline = Instant::now() + LIMIT;
    while running(server).len() != count {
        assert!(Instant::now() < deadline, "running: {:?}", running(server));
        tokio::task::yield_now().await;
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[tokio::test]
async fn cancelling_a_sign_in_stops_its_login() {
    fake_sandbox();
    let server = Server::new(0);
    let session = start(&server).await;
    let id = session["id"].as_str().unwrap();
    wait_until(&server, id, |s| s["step"] == "waiting").await;
    until_running(&server, 1).await;
    assert!(running(&server)[0].starts_with("login-"));

    let (status, body) = server
        .http("DELETE", &format!("/api/v1/credentials/oauth/{id}"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["session"]["status"], "failed");
    assert_eq!(body["session"]["error"], "Sign-in cancelled");

    until_running(&server, 0).await;
    let session = wait_until(&server, id, |_| true).await;
    assert_eq!(session["status"], "failed");
}

#[tokio::test]
async fn a_sign_in_that_succeeds_stops_its_login() {
    fake_sandbox();
    let server = Server::new(0);
    let session = start(&server).await;
    let id = session["id"].as_str().unwrap();
    wait_until(&server, id, |s| s["step"] == "waiting").await;
    until_running(&server, 1).await;

    let login = server
        .tmp
        .path()
        .join("data/oauth/claude/.credentials.json");
    std::fs::write(login, r#"{"claudeAiOauth":{"accessToken":"a-token"}}"#).unwrap();
    let session = wait_until(&server, id, |s| s["status"] != "pending").await;
    assert_eq!(session["status"], "succeeded", "{session}");
    // Well before the login program ends by itself.
    let ended = tokio::time::timeout(Duration::from_secs(5), until_running(&server, 0));
    ended.await.expect("the login program still runs");
}

#[tokio::test]
async fn cancelling_a_sign_in_during_the_install_stops_the_install() {
    fake_sandbox();
    let server = Server::new(0);
    std::fs::write(server.tmp.path().join("data").join("slow-install"), "").unwrap();
    let session = start(&server).await;
    until_running(&server, 1).await;
    assert!(running(&server)[0].starts_with("install-"));

    let id = session["id"].as_str().unwrap();
    server
        .http("DELETE", &format!("/api/v1/credentials/oauth/{id}"), None)
        .await;
    until_running(&server, 0).await;
}

#[tokio::test(start_paused = true)]
async fn an_install_that_hits_its_time_limit_stops_it() {
    fake_sandbox();
    let server = Server::new(0);
    std::fs::write(server.tmp.path().join("data").join("slow-install"), "").unwrap();
    let session = start(&server).await;
    // The clock stays still until the install runs.
    until_running(&server, 1).await;

    // Nothing else to do: the paused clock jumps the 10 minutes.
    let id = session["id"].as_str().unwrap();
    let session = wait_until(&server, id, |s| s["status"] != "pending").await;
    let error = session["error"].as_str().unwrap();
    assert!(error.contains("10 minutes"), "{error}");
    until_running(&server, 0).await;
}

#[tokio::test]
async fn a_sign_in_that_hits_its_time_limit_stops_its_login() {
    fake_sandbox();
    let server = Server::new(0);
    // Installed already: one install at a time runs in this process, and the others wait.
    let payload = polvo::vendor::payload_root(&server.tmp.path().join("data"));
    let adapter = "claude-agent-acp/node_modules/@agentclientprotocol/claude-agent-acp/dist";
    std::fs::create_dir_all(payload.join(adapter)).unwrap();
    std::fs::create_dir_all(payload.join("bin")).unwrap();
    for file in ["bin/claude", "bin/agy", &format!("{adapter}/index.js")] {
        std::fs::write(payload.join(file), "").unwrap();
    }
    std::fs::write(payload.join("READY"), polvo::vendor::ready_text()).unwrap();
    let start = json!({ "provider": "antigravity", "alias": "Antigravity" });
    let uri = "/api/v1/credentials/oauth/start";
    let (_, body) = server.http("POST", uri, Some(start)).await;
    let session = body["session"].clone();
    let id = session["id"].as_str().unwrap();
    wait_until(&server, id, |s| s["step"] == "waiting").await;
    until_running(&server, 1).await;

    // The paused clock jumps the 15 minutes.
    tokio::time::pause();
    let session = wait_until(&server, id, |s| s["status"] != "pending").await;
    assert_eq!(session["error"], "sign-in timed out", "{session}");
    until_running(&server, 0).await;
}

#[tokio::test]
async fn cancelling_an_unknown_sign_in_is_not_found() {
    let server = Server::new(0);
    let (status, _) = server
        .http("DELETE", "/api/v1/credentials/oauth/oauth_nothing", None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
