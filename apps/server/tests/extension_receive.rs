//! The `receive` runner through the stand-in sandbox.

use std::collections::BTreeMap;
use std::path::Path;

use polvo::extensions::{ReceiveInput, ReceivedEvent, run_receive};
use serde_json::json;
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

    // A failed exit that says nothing, and one that says too much: the start and the end stay.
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
    assert_eq!(err.chars().count(), 400);
    assert!(
        err.starts_with("extension echo receive failed: prefix-000"),
        "{err}"
    );
    assert!(err.contains("000 … 000") && err.ends_with("000"), "{err}");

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
async fn an_extension_without_a_receive_program_is_refused() {
    let tmp = extension("echo null");
    std::fs::write(
        tmp.path().join("extensions/echo/extension.yaml"),
        "api: 0\ntitle: Echo\n",
    )
    .unwrap();
    let err = receive(tmp.path(), &ReceiveInput::default())
        .await
        .unwrap_err();
    let why = "could not run, and will be tried again: extension echo has no `receive` program";
    assert_eq!(err, format!("extension echo receive {why}"));
}

/// What `receive` printed came from the internet, and its error is kept and shown.
#[tokio::test]
async fn an_error_is_short_and_has_no_control_characters_whatever_receive_printed() {
    let bounded = |err: &str| {
        assert!(
            err.chars().count() <= 400,
            "{} characters",
            err.chars().count()
        );
        assert!(!err.chars().any(char::is_control), "{err:?}");
    };

    // An unknown key of 60,000 characters.
    let tmp = extension(r#"exec python3 -c 'import json; print(json.dumps({"k" * 60000: 1}))'"#);
    let err = receive(tmp.path(), &ReceiveInput::default())
        .await
        .unwrap_err();
    bounded(&err);
    assert!(
        err.starts_with(
            "extension echo receive did not answer with an event or null: unknown field `kkk"
        ),
        "{err}"
    );
    assert!(err.contains("kkk … kkk"), "{err}");

    // An event name of escape codes and new lines.
    let tmp = extension(
        r#"exec python3 -c 'import json; print(json.dumps({"event": "\x1b[31m\n" * 1000, "id": "1", "conversation": "c", "from": "u", "text": ""}))'"#,
    );
    let err = receive(tmp.path(), &ReceiveInput::default())
        .await
        .unwrap_err();
    bounded(&err);
    assert!(
        err.starts_with("extension echo receive returned invalid event: "),
        "{err}"
    );

    // A failed exit with NUL, an escape code and new lines on stderr.
    let tmp = extension(r#"printf 'first\n\000\033[2Jlast' >&2; exit 1"#);
    let err = receive(tmp.path(), &ReceiveInput::default())
        .await
        .unwrap_err();
    assert_eq!(err, "extension echo receive failed: first [2Jlast");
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
