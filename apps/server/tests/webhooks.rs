//! The webhook route: a service sends an event without a login, and Polvo checks its
//! signature, saves it and answers.

mod support;

use std::time::Duration;

use axum::body::Body;
use axum::response::Response;
use chrono::Utc;
use http::{Request, StatusCode, header};
use rusqlite::Connection;
use serde_json::{Value, json};
use support::{Fixture, hmac_sha256, signature, signed_request as request};
use tower::ServiceExt;

const SECRET: &str = "made-up-signing-secret";
const MENTION: &str =
    r#"{"type":"event_callback","event_id":"Ev1","event":{"type":"app_mention"}}"#;
const WEBHOOK: &str = "webhook: { signing: slack-v0, secret: signing_secret }
events:
  mention: { description: Someone mentions the bot }
receive: { run: [python3, receive.py] }";

fn install(fx: &Fixture, id: &str, webhook: &str) {
    let manifest = format!(
        "api: 0
title: Slack
credentials:
  - {{ key: bot_token, label: Bot token }}
  - {{ key: signing_secret, label: Signing secret }}
{webhook}"
    );
    let dir = fx.services.data_dir.join("extensions").join(id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("extension.yaml"), manifest).unwrap();
}

/// Connects the extension in the space and gives the path of its webhook.
async fn connect(fx: &Fixture, id: &str) -> String {
    let uri = format!("/api/v1/spaces/{}/extensions/{id}", fx.space_id);
    let credentials = json!({ "bot_token": "xoxb-made-up", "signing_secret": SECRET });
    let (status, answer) = fx
        .http("PUT", &uri, Some(json!({ "credentials": credentials })))
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let token = fx.storage.webhook_token(&fx.space_id, &id.parse().unwrap());
    format!("/webhooks/{}", token.unwrap().unwrap())
}

/// A server with Slack installed and connected, and the path of its webhook.
async fn slack() -> (Fixture, String) {
    let fx = Fixture::new(0);
    install(&fx, "slack", WEBHOOK);
    let path = connect(&fx, "slack").await;
    (fx, path)
}

async fn send(fx: &Fixture, request: Request<Body>) -> (StatusCode, String, String) {
    let response: Response = fx.app.clone().oneshot(request).await.unwrap();
    let kind = response.headers().get(header::CONTENT_TYPE);
    let kind = kind.map_or("", |kind| kind.to_str().unwrap()).to_string();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024);
    let text = String::from_utf8(bytes.await.unwrap().to_vec()).unwrap();
    (status, kind, text)
}

/// Sends `body` signed with `secret` at `time`.
async fn post(
    fx: &Fixture,
    path: &str,
    secret: &str,
    time: i64,
    body: &str,
) -> (StatusCode, String, String) {
    let signature = signature(secret, time, body.as_bytes());
    send(fx, request(path, time, &signature, body.to_string())).await
}

/// The headers and the body of every saved event, in the order they came.
fn saved(fx: &Fixture) -> Vec<(Value, String)> {
    let conn = Connection::open(fx.services.data_dir.join("polvo.sqlite3")).unwrap();
    let mut rows = conn
        .prepare("SELECT headers_json, body FROM received_events ORDER BY id")
        .unwrap();
    let rows = rows.query_map([], |row| {
        let headers: String = row.get(0)?;
        Ok((serde_json::from_str(&headers).unwrap(), row.get(1)?))
    });
    rows.unwrap().collect::<Result<_, _>>().unwrap()
}

async fn woken(fx: &Fixture) -> bool {
    let wait = Duration::from_millis(200);
    tokio::time::timeout(wait, fx.event_received.notified())
        .await
        .is_ok()
}

#[tokio::test]
async fn a_signed_event_is_saved_once_and_wakes_who_listens() {
    let (fx, path) = slack().await;
    let now = Utc::now().timestamp();

    // As a proxy in front of Polvo may send it, with headers of its own.
    let signature = signature(SECRET, now, MENTION.as_bytes());
    let mut first = request(&path, now, &signature, MENTION);
    for (name, value) in [
        (header::CONTENT_TYPE, "application/json"),
        (header::AUTHORIZATION, "Basic made-up"),
        (header::COOKIE, "proxy_session=made-up"),
    ] {
        first.headers_mut().insert(name, value.parse().unwrap());
    }
    let answer = send(&fx, first).await;
    assert_eq!((answer.0, answer.2.as_str()), (StatusCode::OK, ""));
    let events = saved(&fx);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].1, MENTION);
    let kept = json!({
        "content-type": "application/json",
        "x-slack-request-timestamp": now.to_string(),
        "x-slack-signature": signature,
    });
    assert_eq!(events[0].0, kept);
    assert!(woken(&fx).await);

    // The same request again: answered, and neither saved nor a reason to wake.
    let answer = post(&fx, &path, SECRET, now, MENTION).await;
    assert_eq!(answer.0, StatusCode::OK);
    assert_eq!(saved(&fx).len(), 1);
    assert!(!woken(&fx).await);

    // The service's own retry is signed at another time. It is saved; its `id` drops it later.
    let answer = post(&fx, &path, SECRET, now - 1, MENTION).await;
    assert_eq!(answer.0, StatusCode::OK);
    assert_eq!(saved(&fx).len(), 2);
}

#[tokio::test]
async fn a_caller_who_hangs_up_during_the_save_still_wakes_who_listens() {
    let (fx, path) = slack().await;
    let now = Utc::now().timestamp();
    let other = Connection::open(fx.services.data_dir.join("polvo.sqlite3")).unwrap();
    other.execute_batch("BEGIN IMMEDIATE").unwrap();

    // The save waits for the other writer, and the request is dropped, as on a hang-up.
    let answer = post(&fx, &path, SECRET, now, MENTION);
    let hang_up = tokio::time::timeout(Duration::from_millis(500), answer).await;
    assert!(hang_up.is_err(), "{hang_up:?}");
    other.execute_batch("COMMIT").unwrap();

    let wake = fx.event_received.notified();
    let woken = tokio::time::timeout(Duration::from_secs(5), wake).await;
    assert!(woken.is_ok());
    assert_eq!(saved(&fx).len(), 1);
}

#[tokio::test]
async fn a_setup_challenge_is_echoed_as_plain_text_only_when_it_is_signed() {
    let (fx, path) = slack().await;
    let now = Utc::now().timestamp();
    let body = r#"{"type":"url_verification","challenge":"<b>abc123</b>"}"#;

    let (status, kind, text) = post(&fx, &path, SECRET, now, body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(kind, "text/plain; charset=utf-8");
    assert_eq!(text, "<b>abc123</b>");

    let (status, _, text) = post(&fx, &path, "another-secret", now, body).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(!text.contains("abc123"), "{text}");

    assert!(saved(&fx).is_empty());
    assert!(!woken(&fx).await);
}

#[tokio::test]
async fn the_service_can_check_the_address_during_the_setup_and_send_nothing_else() {
    let fx = Fixture::new(0);
    install(&fx, "slack", WEBHOOK);
    let uri = format!("/api/v1/spaces/{}/extensions/slack", fx.space_id);
    let step = async |body: Value| {
        let (status, slack) = fx.http("PUT", &format!("{uri}/setup"), Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{slack}");
        slack
    };
    let secret = |secret: &str| json!({ "credentials": { "signing_secret": secret } });
    let now = Utc::now().timestamp();
    let challenge = r#"{"type":"url_verification","challenge":"abc123"}"#;

    step(json!({})).await;
    let token = fx
        .storage
        .webhook_token(&fx.space_id, &"slack".parse().unwrap());
    let path = format!("/webhooks/{}", token.unwrap().unwrap());
    let mut told = fx.storage.event_streams.subscribe(&fx.space_id);
    // Without the signing secret nothing can be checked, and a wrong one is no check.
    let early = post(&fx, &path, SECRET, now, challenge).await;
    assert_eq!(early.0, StatusCode::UNAUTHORIZED);
    step(secret(SECRET)).await;
    assert!(told.try_recv().is_err());
    let slack = step(json!({})).await;
    assert!(slack.get("webhook_checked_at").is_none() && slack.get("webhook_refused_at").is_none());
    // Another secret is in Slack: the page is told, once.
    for _ in 0..2 {
        let wrong = post(&fx, &path, "another-secret", now, challenge).await;
        assert_eq!(wrong, early);
    }
    assert_eq!(told.try_recv().unwrap().kind, "extensions.changed");
    assert!(told.try_recv().is_err());
    let slack = step(json!({})).await;
    assert!(slack.get("webhook_checked_at").is_none());
    assert!(slack["webhook_refused_at"].is_string());
    // A new secret forgets it.
    let slack = step(secret("a-third-secret")).await;
    assert!(slack.get("webhook_refused_at").is_none());
    post(&fx, &path, SECRET, now, challenge).await;
    assert_eq!(told.try_recv().unwrap().kind, "extensions.changed");
    step(secret(SECRET)).await;

    // The bot token is not there yet.
    let (status, _, text) = post(&fx, &path, SECRET, now, challenge).await;
    assert_eq!((status, text.as_str()), (StatusCode::OK, "abc123"));
    assert_eq!(told.try_recv().unwrap().kind, "extensions.changed");
    let slack = step(json!({})).await;
    assert_eq!(slack["state"], "in_setup");
    assert!(slack["webhook_checked_at"].is_string());
    // Once one passed, a wrong one says nothing about the secret.
    post(&fx, &path, "another-secret", now, challenge).await;
    let slack = step(json!({})).await;
    assert!(slack["webhook_checked_at"].is_string() && slack.get("webhook_refused_at").is_none());

    // An event is refused like any other bad request, and not kept.
    assert_eq!(post(&fx, &path, SECRET, now, MENTION).await, early);
    assert!(saved(&fx).is_empty());

    // The same secret again keeps the check, another one forgets it.
    let slack = step(secret(SECRET)).await;
    assert!(slack["webhook_checked_at"].is_string());
    let slack = step(secret("a-new-secret")).await;
    assert!(slack.get("webhook_checked_at").is_none());

    // The connection has the same address, and takes events.
    assert_eq!(connect(&fx, "slack").await, path);
    let event = post(&fx, &path, SECRET, now, MENTION).await;
    assert_eq!(event.0, StatusCode::OK);
    assert_eq!(saved(&fx).len(), 1);
}

/// A connection from before the check was noted has none, and works.
#[tokio::test]
async fn the_first_signed_event_counts_as_a_check_and_clears_a_refusal() {
    let (fx, path) = slack().await;
    let now = Utc::now().timestamp();
    let list = format!("/api/v1/spaces/{}/extensions", fx.space_id);
    let noted = async || {
        let slack = fx.http("GET", &list, None).await.1["extensions"][0].clone();
        let is_there = |key: &str| slack.get(key).is_some();
        (
            is_there("webhook_checked_at"),
            is_there("webhook_refused_at"),
        )
    };
    assert_eq!(noted().await, (false, false));
    // Too old, so nothing is known about its secret.
    post(&fx, &path, SECRET, now - 301, MENTION).await;
    assert_eq!(noted().await, (false, false));
    post(&fx, &path, "another-secret", now, MENTION).await;
    assert_eq!(noted().await, (false, true));
    post(&fx, &path, SECRET, now, MENTION).await;
    assert_eq!(noted().await, (true, false));
}

#[tokio::test]
async fn the_address_of_a_setup_ends_when_it_is_removed() {
    let fx = Fixture::new(0);
    install(&fx, "slack", WEBHOOK);
    let uri = format!("/api/v1/spaces/{}/extensions/slack", fx.space_id);
    let body = json!({ "credentials": { "signing_secret": SECRET } });
    let set_up = fx.http("PUT", &format!("{uri}/setup"), Some(body)).await;
    assert_eq!(set_up.0, StatusCode::OK);
    let token = fx
        .storage
        .webhook_token(&fx.space_id, &"slack".parse().unwrap());
    let path = format!("/webhooks/{}", token.unwrap().unwrap());
    let now = Utc::now().timestamp();
    let challenge = r#"{"type":"url_verification","challenge":"abc123"}"#;
    let answer = post(&fx, &path, SECRET, now, challenge).await;
    assert_eq!(answer.0, StatusCode::OK);

    assert_eq!(fx.http("DELETE", &uri, None).await.0, StatusCode::OK);
    let answer = post(&fx, &path, SECRET, now, challenge).await;
    assert_eq!(answer.0, StatusCode::UNAUTHORIZED);
    assert_ne!(connect(&fx, "slack").await, path);
}

#[tokio::test]
async fn every_refusal_is_the_same_answer() {
    let (fx, path) = slack().await;
    install(&fx, "plain", "");
    let no_webhook = connect(&fx, "plain").await;
    // Connected to post only: the signing secret was never given.
    install(&fx, "posts", WEBHOOK);
    let uri = format!("/api/v1/spaces/{}/extensions/posts", fx.space_id);
    let body = json!({ "credentials": { "bot_token": "xoxb-made-up" } });
    assert_eq!(fx.http("PUT", &uri, Some(body)).await.0, StatusCode::OK);
    let token = fx
        .storage
        .webhook_token(&fx.space_id, &"posts".parse().unwrap());
    let no_secret = format!("/webhooks/{}", token.unwrap().unwrap());
    let now = Utc::now().timestamp();

    let unknown = post(&fx, "/webhooks/no-such-token", SECRET, now, MENTION).await;
    assert_eq!(unknown.0, StatusCode::UNAUTHORIZED);
    assert_eq!(unknown.2, "unauthorized");

    let good = signature(SECRET, now, MENTION.as_bytes());
    let not_text = signature(SECRET, now, &[0xff, 0xfe]);
    let refused = [
        post(&fx, &path, "another-secret", now, MENTION).await,
        // Well outside the window on each side, however long the machine takes to check.
        post(&fx, &path, SECRET, now - 600, MENTION).await,
        post(&fx, &path, SECRET, now + 600, MENTION).await,
        // Another body than the one that was signed.
        send(&fx, request(&path, now, &good, "{}")).await,
        send(&fx, request(&path, now, &not_text, vec![0xff, 0xfe])).await,
        post(&fx, &no_webhook, SECRET, now, MENTION).await,
        post(&fx, &no_secret, SECRET, now, MENTION).await,
        post(&fx, &no_secret, "", now, MENTION).await,
        // Without the two headers.
        send(&fx, {
            let mut request = request(&path, now, &good, MENTION);
            request.headers_mut().remove("x-slack-signature");
            request.headers_mut().remove("x-slack-request-timestamp");
            request
        })
        .await,
    ];
    for (n, answer) in refused.iter().enumerate() {
        assert_eq!(*answer, unknown, "refusal {n}");
    }

    // The extension's folder is gone, and then the connection is.
    std::fs::remove_dir_all(fx.services.data_dir.join("extensions/slack")).unwrap();
    assert_eq!(post(&fx, &path, SECRET, now, MENTION).await, unknown);
    let uri = format!("/api/v1/spaces/{}/extensions/slack", fx.space_id);
    assert_eq!(fx.http("DELETE", &uri, None).await.0, StatusCode::OK);
    assert_eq!(post(&fx, &path, SECRET, now, MENTION).await, unknown);

    assert!(saved(&fx).is_empty());
}

#[tokio::test]
async fn the_path_stays_through_a_change_and_ends_with_the_connection() {
    let (fx, path) = slack().await;
    let now = Utc::now().timestamp();
    assert_eq!(path.len(), "/webhooks/".len() + 64);
    assert!(!path.contains(fx.space_id.as_str()) && !path.contains("slack"));

    // A change of the connection, here the same values again.
    assert_eq!(connect(&fx, "slack").await, path);
    assert_eq!(
        post(&fx, &path, SECRET, now, MENTION).await.0,
        StatusCode::OK
    );
    assert_eq!(saved(&fx).len(), 1);

    // Removing the connection removes what it received, and a new one has a new path.
    let uri = format!("/api/v1/spaces/{}/extensions/slack", fx.space_id);
    assert_eq!(fx.http("DELETE", &uri, None).await.0, StatusCode::OK);
    assert!(saved(&fx).is_empty());
    let new_path = connect(&fx, "slack").await;
    assert_ne!(new_path, path);
    let old = post(&fx, &path, SECRET, now, MENTION).await;
    assert_eq!(old.0, StatusCode::UNAUTHORIZED);
    let new = post(&fx, &new_path, SECRET, now, MENTION).await;
    assert_eq!(new.0, StatusCode::OK);
}

#[tokio::test]
async fn a_body_over_the_limit_is_not_read() {
    let (fx, path) = slack().await;
    let now = Utc::now().timestamp();
    let at_the_limit = format!("{{\"text\":\"{}\"}}", "a".repeat(256 * 1024 - 11));
    assert_eq!(at_the_limit.len(), 256 * 1024);
    let over = format!("{at_the_limit} ");

    assert_eq!(
        post(&fx, &path, SECRET, now, &at_the_limit).await.0,
        StatusCode::OK
    );
    // Whether a connection has the token or not.
    for path in [path.as_str(), "/webhooks/no-such-token"] {
        let (status, ..) = post(&fx, path, SECRET, now, &over).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    }
    assert_eq!(saved(&fx).len(), 1);
}

#[tokio::test]
async fn a_request_from_another_host_or_from_a_page_is_refused_before_the_check() {
    let (fx, path) = slack().await;
    let now = Utc::now().timestamp();
    let good = signature(SECRET, now, MENTION.as_bytes());
    for (name, value) in [
        (header::HOST, "polvo.example.com"),
        (header::ORIGIN, "https://evil.example.com"),
    ] {
        let mut request = request(&path, now, &good, MENTION);
        request.headers_mut().insert(name, value.parse().unwrap());
        assert_eq!(send(&fx, request).await.0, StatusCode::FORBIDDEN);
    }
    assert!(saved(&fx).is_empty());
}

const BODY_SIGNED: &str =
    "webhook: { signing: hmac-sha256, signature_header: x-hub-signature-256, secret: signing_secret }
events:
  comment: { description: Someone comments }
receive: { run: [python3, receive.py] }";

/// A request with each of `signatures` in the header that `BODY_SIGNED` names.
fn body_signed(path: &str, signatures: &[&str], body: impl Into<Body>) -> Request<Body> {
    let mut request = Request::builder().method("POST").uri(path);
    request = request.header(header::HOST, "127.0.0.1:4141");
    for signature in signatures {
        request = request.header("X-Hub-Signature-256", signature.as_bytes());
    }
    request.body(body.into()).unwrap()
}

/// The secret, the body and the signature are the example in GitHub's docs, "Validating webhook
/// deliveries".
#[tokio::test]
async fn a_signature_of_the_body_alone_is_taken_from_the_header_that_the_manifest_names() {
    let fx = Fixture::new(0);
    install(&fx, "github", BODY_SIGNED);
    let path = connect(&fx, "github").await;
    let uri = format!("/api/v1/spaces/{}/extensions/github", fx.space_id);
    let secret = json!({ "credentials": { "signing_secret": "It's a Secret to Everybody" } });
    assert_eq!(fx.http("PUT", &uri, Some(secret)).await.0, StatusCode::OK);
    let hex = "757107ea0eb2509fc211221cce984b8a37570b6d7586c22c46f4379c8b043e17";
    let prefixed = format!("sha256={hex}");

    let mut first = body_signed(&path, &[&prefixed], "Hello, World!");
    for (name, value) in [
        ("authorization", "Basic made-up"),
        ("x-github-event", "ping"),
    ] {
        first.headers_mut().insert(name, value.parse().unwrap());
    }
    let answer = send(&fx, first).await;
    assert_eq!((answer.0, answer.2.as_str()), (StatusCode::OK, ""));
    let kept = (
        json!({ "x-hub-signature-256": prefixed }),
        "Hello, World!".to_string(),
    );
    assert_eq!(saved(&fx), std::slice::from_ref(&kept));
    assert!(woken(&fx).await);

    // No time is signed, so the same body is the same request, however its signature is written.
    for again in [prefixed.as_str(), hex, &hex.to_uppercase()] {
        let answer = send(&fx, body_signed(&path, &[again], "Hello, World!")).await;
        assert_eq!(answer.0, StatusCode::OK, "{again}");
    }
    assert_eq!(saved(&fx), [kept]);
    assert!(!woken(&fx).await);
}

#[tokio::test]
async fn a_signature_of_the_body_that_is_missing_or_not_one_is_refused_like_any_other() {
    let fx = Fixture::new(0);
    install(&fx, "github", BODY_SIGNED);
    let path = connect(&fx, "github").await;
    // Connected without the secret of its webhook.
    install(&fx, "posts", BODY_SIGNED);
    let uri = format!("/api/v1/spaces/{}/extensions/posts", fx.space_id);
    let body = json!({ "credentials": { "bot_token": "made-up" } });
    assert_eq!(fx.http("PUT", &uri, Some(body)).await.0, StatusCode::OK);
    let token = (fx.storage).webhook_token(&fx.space_id, &"posts".parse().unwrap());
    let no_secret = format!("/webhooks/{}", token.unwrap().unwrap());

    let good = hmac_sha256(SECRET, MENTION.as_bytes());
    let signed_with_nothing = hmac_sha256("", MENTION.as_bytes());
    let now = Utc::now().timestamp();
    let refused = [
        ("no header", body_signed(&path, &[], MENTION)),
        ("twice", body_signed(&path, &[&good, &good], MENTION)),
        (
            "two in one",
            body_signed(&path, &[&format!("{good},{good}")], MENTION),
        ),
        ("empty", body_signed(&path, &[""], MENTION)),
        ("only the prefix", body_signed(&path, &["sha256="], MENTION)),
        (
            "two prefixes",
            body_signed(&path, &[&format!("sha256=sha256={good}")], MENTION),
        ),
        (
            "another prefix",
            body_signed(&path, &[&format!("sha1={good}")], MENTION),
        ),
        ("not hex", body_signed(&path, &[&"z".repeat(64)], MENTION)),
        ("not ASCII", body_signed(&path, &["é"], MENTION)),
        ("too short", body_signed(&path, &[&good[..62]], MENTION)),
        (
            "too long",
            body_signed(&path, &[&format!("{good}00")], MENTION),
        ),
        ("another body", body_signed(&path, &[&good], "{}")),
        (
            "another secret",
            body_signed(
                &path,
                &[&hmac_sha256("another", MENTION.as_bytes())],
                MENTION,
            ),
        ),
        // The scheme is the one of the manifest, never the one of the request.
        (
            "signed as Slack does",
            request(
                &path,
                now,
                &signature(SECRET, now, MENTION.as_bytes()),
                MENTION,
            ),
        ),
        ("no secret", body_signed(&no_secret, &[&good], MENTION)),
        (
            "no secret, signed with an empty one",
            body_signed(&no_secret, &[&signed_with_nothing], MENTION),
        ),
    ];
    for (why, request) in refused {
        let answer = send(&fx, request).await;
        assert_eq!(answer.0, StatusCode::UNAUTHORIZED, "{why}");
        assert_eq!(answer.2, "unauthorized", "{why}");
    }
    assert!(saved(&fx).is_empty());
    let answer = send(&fx, body_signed(&path, &[&good], MENTION)).await;
    assert_eq!(answer.0, StatusCode::OK);
}

/// Such a service asks nothing that wants an answer: its first signed request is the check.
#[tokio::test]
async fn a_signed_request_checks_the_address_and_no_challenge_is_echoed() {
    let fx = Fixture::new(0);
    install(&fx, "github", BODY_SIGNED);
    let uri = format!("/api/v1/spaces/{}/extensions/github", fx.space_id);
    let body = json!({ "credentials": { "signing_secret": SECRET } });
    let set_up = fx.http("PUT", &format!("{uri}/setup"), Some(body)).await;
    assert_eq!(set_up.0, StatusCode::OK);
    let token = (fx.storage).webhook_token(&fx.space_id, &"github".parse().unwrap());
    let path = format!("/webhooks/{}", token.unwrap().unwrap());
    let noted = async || {
        let list = format!("/api/v1/spaces/{}/extensions", fx.space_id);
        let github = fx.http("GET", &list, None).await.1["extensions"][0].clone();
        ["webhook_checked_at", "webhook_refused_at"].map(|key| github.get(key).is_some())
    };
    let challenge = r#"{"type":"url_verification","challenge":"abc123"}"#;
    let good = hmac_sha256(SECRET, challenge.as_bytes());
    let wrong = hmac_sha256("another-secret", challenge.as_bytes());

    send(&fx, body_signed(&path, &[&wrong], challenge)).await;
    assert_eq!(noted().await, [false, true]);
    // During the setup the first one counts as the check, so the service sees that it passed.
    let answer = send(&fx, body_signed(&path, &[&good], challenge)).await;
    assert_eq!((answer.0, answer.2.as_str()), (StatusCode::OK, ""));
    assert_eq!(noted().await, [true, false]);
    // What comes after it is refused like every event then: the service can send it again.
    let answer = send(&fx, body_signed(&path, &[&good], challenge)).await;
    assert_eq!(answer.0, StatusCode::UNAUTHORIZED);
    assert!(saved(&fx).is_empty());

    // Once connected, a body that looks like Slack's challenge is an event.
    assert_eq!(connect(&fx, "github").await, path);
    let answer = send(&fx, body_signed(&path, &[&good], challenge)).await;
    assert_eq!((answer.0, answer.2.as_str()), (StatusCode::OK, ""));
    assert_eq!(saved(&fx).len(), 1);
}

/// Everything that the server logs in this process.
fn log() -> &'static std::sync::Mutex<Vec<u8>> {
    static LOG: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());
    static ONCE: std::sync::Once = std::sync::Once::new();
    struct Lines;
    impl std::io::Write for Lines {
        fn write(&mut self, text: &[u8]) -> std::io::Result<usize> {
            LOG.lock().unwrap().write(text)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    ONCE.call_once(|| {
        let lines = tracing_subscriber::fmt().with_ansi(false);
        lines.with_writer(|| Lines).init();
    });
    &LOG
}

/// The caller learns nothing, so the owner finds a misspelt header in the log.
#[tokio::test]
async fn a_missing_signature_header_is_named_in_the_log_and_no_value_is() {
    let log = log();
    let fx = Fixture::new(0);
    install(&fx, "github", BODY_SIGNED);
    let path = connect(&fx, "github").await;
    let mut request = body_signed(&path, &[], MENTION);
    let other = "sha1=made-up-value".parse().unwrap();
    request.headers_mut().insert("x-hub-signature", other);
    assert_eq!(send(&fx, request).await.0, StatusCode::UNAUTHORIZED);

    let text = String::from_utf8(log.lock().unwrap().clone()).unwrap();
    let ours = |line: &&str| line.contains(fx.space_id.as_str()) && line.contains("WARN");
    let lines: Vec<&str> = text.lines().filter(ours).collect();
    assert_eq!(lines.len(), 1, "{text}");
    assert!(lines[0].contains("x-hub-signature-256") && lines[0].contains("github"));
    assert!(!text.contains("made-up-value") && !text.contains(&path[10..]));
}
