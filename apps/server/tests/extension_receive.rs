//! Webhook signature verification and `receive` runner tests using the stand-in sandbox.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use chrono::{DateTime, Utc};
use http::{HeaderMap, HeaderValue};
use polvo::extensions::{
    ReceiveInput, ReceivedEvent, SignatureError, WebhookSigning, run_receive, verify_webhook,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use tempfile::TempDir;

/// A data folder with the extension `echo`, whose `receive` program runs `script` via `sh`.
fn extension(script: &str) -> TempDir {
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/fake_action_sandbox.sh"
    );
    // SAFETY: every test of this process sets the same value.
    unsafe { std::env::set_var("POLVO_SANDBOX_COMMAND", fixture) };
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("extensions/echo");
    std::fs::create_dir_all(&dir).unwrap();
    let manifest = json!({
        "api": 0,
        "title": "Echo",
        "credentials": [{ "key": "signing_secret", "label": "Signing secret" }],
        "webhook": { "signing": "slack-v0", "secret": "signing_secret" },
        "events": {
            "ping": { "description": "A test event" }
        },
        "receive": { "run": ["sh", "receive.sh"] },
    });
    std::fs::write(dir.join("extension.yaml"), manifest.to_string()).unwrap();
    std::fs::write(dir.join("receive.sh"), script).unwrap();
    tmp
}

async fn receive(data_dir: &Path, input: &ReceiveInput) -> Result<Option<ReceivedEvent>, String> {
    let id = "echo".parse().unwrap();
    run_receive(data_dir, &id, input)
        .await
        .map_err(|err| format!("{err:#}"))
}

fn sign_slack_v0(secret: &str, timestamp: i64, body: &[u8]) -> HeaderMap {
    let ts = timestamp.to_string();
    let mut key = [0u8; 64];
    let bytes = secret.as_bytes();
    if bytes.len() > 64 {
        key[..32].copy_from_slice(&Sha256::digest(bytes));
    } else {
        key[..bytes.len()].copy_from_slice(bytes);
    }
    let mut inner = Sha256::new();
    inner.update(key.map(|b| b ^ 0x36));
    inner.update(b"v0:");
    inner.update(ts.as_bytes());
    inner.update(b":");
    inner.update(body);
    let inner_digest = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(key.map(|b| b ^ 0x5c));
    outer.update(inner_digest);
    let mac = outer.finalize();

    let mut headers = HeaderMap::new();
    headers.insert(
        "x-slack-request-timestamp",
        HeaderValue::from_str(&ts).unwrap(),
    );
    headers.insert(
        "x-slack-signature",
        HeaderValue::from_str(&format!("v0={}", hex::encode(mac))).unwrap(),
    );
    headers
}

fn at(secs: i64) -> DateTime<Utc> {
    DateTime::from_timestamp(secs, 0).unwrap()
}

#[test]
fn webhook_signature_accepts_good_and_rejects_wrong_old_and_one_byte_tampered() {
    let secret = "whsec_test_signing_secret";
    let now_secs = 1_700_000_000i64;
    let body = br#"{"type":"event_callback","event_id":"Ev123","event":{"text":"hi"}}"#;
    let headers = sign_slack_v0(secret, now_secs, body);

    // Good signature within the window passes.
    let verified = verify_webhook(
        WebhookSigning::SlackV0,
        secret,
        &headers,
        body,
        at(now_secs + 60),
    )
    .unwrap();
    assert_eq!(verified.body(), body);
    assert_eq!(verified.challenge(), None);

    // Wrong signature (wrong secret or corrupted digest) fails.
    assert_eq!(
        verify_webhook(
            WebhookSigning::SlackV0,
            "wrong_secret",
            &headers,
            body,
            at(now_secs)
        )
        .unwrap_err(),
        SignatureError::InvalidSignature
    );
    let mut wrong_sig = headers.clone();
    wrong_sig.insert(
        "x-slack-signature",
        HeaderValue::from_static(
            "v0=0000000000000000000000000000000000000000000000000000000000000000",
        ),
    );
    assert_eq!(
        verify_webhook(
            WebhookSigning::SlackV0,
            secret,
            &wrong_sig,
            body,
            at(now_secs)
        )
        .unwrap_err(),
        SignatureError::InvalidSignature
    );

    // Old timestamp (> 5 minutes) and future timestamp (> 5 minutes) fail.
    let old_headers = sign_slack_v0(secret, now_secs - 301, body);
    assert_eq!(
        verify_webhook(
            WebhookSigning::SlackV0,
            secret,
            &old_headers,
            body,
            at(now_secs)
        )
        .unwrap_err(),
        SignatureError::TimestampOutOfWindow
    );
    let future_headers = sign_slack_v0(secret, now_secs + 301, body);
    assert_eq!(
        verify_webhook(
            WebhookSigning::SlackV0,
            secret,
            &future_headers,
            body,
            at(now_secs)
        )
        .unwrap_err(),
        SignatureError::TimestampOutOfWindow
    );

    // Body changed by a single byte fails.
    let mut tampered = body.to_vec();
    let idx = tampered.len() - 4;
    tampered[idx] ^= 0x01;
    assert_eq!(
        verify_webhook(
            WebhookSigning::SlackV0,
            secret,
            &headers,
            &tampered,
            at(now_secs)
        )
        .unwrap_err(),
        SignatureError::InvalidSignature
    );
}

#[test]
fn challenge_echo_requires_passing_signature_check_first() {
    let secret = "whsec_challenge_secret";
    let now_secs = 1_700_000_000i64;
    let body = br#"{"type":"url_verification","challenge":"abc123-challenge"}"#;
    let good_headers = sign_slack_v0(secret, now_secs, body);

    // Before/without passing the check (wrong signature, stale timestamp, or tampered body),
    // verify_webhook fails and yields no VerifiedWebhook to read a challenge from.
    assert!(
        verify_webhook(
            WebhookSigning::SlackV0,
            "wrong",
            &good_headers,
            body,
            at(now_secs)
        )
        .is_err()
    );
    assert!(
        verify_webhook(
            WebhookSigning::SlackV0,
            secret,
            &good_headers,
            body,
            at(now_secs + 301)
        )
        .is_err()
    );
    let mut tampered = body.to_vec();
    tampered[0] = b' ';
    assert!(
        verify_webhook(
            WebhookSigning::SlackV0,
            secret,
            &good_headers,
            &tampered,
            at(now_secs)
        )
        .is_err()
    );

    // After the check passes, the plain-text challenge is returned.
    let verified = verify_webhook(
        WebhookSigning::SlackV0,
        secret,
        &good_headers,
        body,
        at(now_secs),
    )
    .unwrap();
    assert_eq!(verified.challenge().as_deref(), Some("abc123-challenge"));
}

#[tokio::test]
async fn receive_gets_only_headers_and_body_and_returns_a_validated_event_or_null() {
    let script = r#"
exec python3 -c '
import json, os, sys
assert os.path.isfile("extension.yaml")
req = json.load(sys.stdin)
assert sorted(req.keys()) == ["body", "headers"], req.keys()
payload = json.loads(req["body"])
if payload.get("drop"):
    print("null")
else:
    print(json.dumps({
        "event": "echo.ping",
        "id": payload["id"],
        "conversation": "C1:1",
        "from": payload["user"],
        "text": payload["text"],
        "data": {"header": req["headers"].get("x-test")},
        "restricted": payload.get("restricted", False),
    }))
'
"#;
    let tmp = extension(script);
    let input = ReceiveInput {
        headers: BTreeMap::from([("x-test".to_string(), "ok".to_string())]),
        body: json!({"id": "Ev1", "user": "U1", "text": "hello", "restricted": true}).to_string(),
    };
    let event = receive(tmp.path(), &input).await.unwrap().unwrap();
    assert_eq!(
        event,
        ReceivedEvent {
            event: "echo.ping".parse().unwrap(),
            id: "Ev1".into(),
            conversation: "C1:1".into(),
            from: "U1".into(),
            text: "hello".into(),
            data: json!({"header": "ok"}),
            restricted: true,
        }
    );

    // `null` drops the webhook cleanly.
    let drop_input = ReceiveInput {
        headers: BTreeMap::new(),
        body: json!({"drop": true}).to_string(),
    };
    assert_eq!(receive(tmp.path(), &drop_input).await.unwrap(), None);
}

#[tokio::test]
async fn receive_that_prints_garbage_nothing_invalid_event_or_too_much_fails() {
    // Garbage (non-JSON).
    let tmp = extension("echo not-json");
    let err = receive(tmp.path(), &ReceiveInput::default())
        .await
        .unwrap_err();
    assert!(
        err.contains("did not answer with an event or null"),
        "{err}"
    );

    // Prints nothing (empty stdout, exit 0).
    let tmp = extension("true");
    let err = receive(tmp.path(), &ReceiveInput::default())
        .await
        .unwrap_err();
    assert!(
        err.contains("did not answer with an event or null"),
        "{err}"
    );

    // Undeclared event or missing sender.
    let tmp = extension(
        r#"echo '{"event":"echo.other","id":"1","conversation":"c","from":"U1","text":"hi"}'"#,
    );
    let err = receive(tmp.path(), &ReceiveInput::default())
        .await
        .unwrap_err();
    assert!(err.contains("undeclared event echo.other"), "{err}");

    let tmp = extension(
        r#"echo '{"event":"echo.ping","id":"1","conversation":"c","from":"","text":"hi"}'"#,
    );
    let err = receive(tmp.path(), &ReceiveInput::default())
        .await
        .unwrap_err();
    assert!(err.contains("empty `from`"), "{err}");

    // Non-zero exit with empty stderr and long stderr (cut to last 400 chars).
    let tmp = extension("exit 2");
    let err = receive(tmp.path(), &ReceiveInput::default())
        .await
        .unwrap_err();
    assert_eq!(
        err,
        "extension echo receive failed: it ended with an error and said nothing"
    );

    let tmp = extension("printf 'prefix-%0420d' 0 >&2; exit 1");
    let err = receive(tmp.path(), &ReceiveInput::default())
        .await
        .unwrap_err();
    assert_eq!(
        err,
        format!("extension echo receive failed: {}", "0".repeat(400))
    );

    // Too much output (> 64 KiB), from a program that never ends by itself.
    let tmp = extension("exec cat /dev/zero");
    let err = receive(tmp.path(), &ReceiveInput::default())
        .await
        .unwrap_err();
    assert!(err.contains("more than 64 KiB"), "{err}");
}

/// Paused Tokio clock so the 15-second limit triggers immediately while the script sleeps.
#[tokio::test(start_paused = true)]
async fn receive_is_stopped_after_fifteen_seconds() {
    let tmp = extension("exec sleep 30");
    let err = receive(tmp.path(), &ReceiveInput::default())
        .await
        .unwrap_err();
    assert!(err.contains("ran longer than 15 seconds"), "{err}");
}

#[tokio::test]
async fn receive_refuses_symlinks_and_missing_receive_program() {
    use std::os::unix::fs::symlink;

    let elsewhere = extension("echo null");
    let tmp = tempfile::tempdir().unwrap();
    let extensions = tmp.path().join("extensions");
    std::fs::create_dir_all(&extensions).unwrap();
    let outside = elsewhere.path().join("extensions/echo");

    // Folder symlink.
    symlink(&outside, extensions.join("echo")).unwrap();
    let err = receive(tmp.path(), &ReceiveInput::default())
        .await
        .unwrap_err();
    assert_eq!(
        err,
        "extension echo: the folder is a link, and Polvo follows none in extensions/"
    );

    // Manifest symlink.
    std::fs::remove_file(extensions.join("echo")).unwrap();
    std::fs::create_dir(extensions.join("echo")).unwrap();
    symlink(
        outside.join("extension.yaml"),
        extensions.join("echo/extension.yaml"),
    )
    .unwrap();
    let err = receive(tmp.path(), &ReceiveInput::default())
        .await
        .unwrap_err();
    assert_eq!(
        err,
        "extension echo: extension.yaml is a link, and Polvo follows none in extensions/"
    );

    // Extension with no `receive` program.
    std::fs::remove_file(extensions.join("echo/extension.yaml")).unwrap();
    std::fs::write(
        extensions.join("echo/extension.yaml"),
        "api: 0\ntitle: Echo\n",
    )
    .unwrap();
    let err = receive(tmp.path(), &ReceiveInput::default())
        .await
        .unwrap_err();
    assert_eq!(err, "extension echo has no `receive` program");
}

#[tokio::test]
async fn receive_limits_how_many_run_at_once() {
    let markers = tempfile::tempdir().unwrap();
    let script = format!(
        r#"
exec python3 -c '
import json, pathlib, sys, time
req = json.load(sys.stdin)
name = req["body"]
root = pathlib.Path({root:?})
active = root / f"{{name}}.active"
active.write_text("1")
count = len(list(root.glob("*.active")))
(root / f"{{name}}.seen").write_text(str(count))
time.sleep(0.25)
active.unlink()
print("null")
'
"#,
        root = markers.path().to_str().unwrap()
    );
    let tmp = extension(&script);
    let run = |label: &str| {
        let data_dir = tmp.path().to_path_buf();
        let input = ReceiveInput {
            headers: BTreeMap::new(),
            body: label.to_string(),
        };
        async move { receive(&data_dir, &input).await.unwrap() }
    };

    let (a, b, c) = tokio::join!(run("a"), run("b"), run("c"));
    assert_eq!((a, b, c), (None, None, None));

    // At most 2 receive programs ran at the same time.
    let max_seen = ["a", "b", "c"]
        .into_iter()
        .map(|label| {
            std::fs::read_to_string(markers.path().join(format!("{label}.seen")))
                .unwrap()
                .parse::<usize>()
                .unwrap()
        })
        .max()
        .unwrap();
    assert!(
        max_seen <= 2,
        "expected at most 2 concurrent receives, saw {max_seen}"
    );
    // Keep Duration imported cleanly if needed later; verify all active markers cleaned up.
    tokio::time::sleep(Duration::from_millis(1)).await;
    assert_eq!(
        std::fs::read_dir(markers.path())
            .unwrap()
            .filter(|e| e
                .as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".active"))
            .count(),
        0
    );
}
