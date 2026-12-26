//! Actions and `receive` of extensions in the real sandbox. The other tests use a stand-in.

use std::collections::BTreeMap;
use std::future::pending;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use polvo::extensions::{
    ActionCall, ActionOutcome, ReceiveInput, ReceivedEvent, run_action, run_receive,
};
use serde_json::json;

const IN_ITS_FOLDER: &str = r#"
[ "$(pwd)" = /extension ] || { echo "it started in $(pwd)" >&2; exit 1; }
[ -f extension.yaml ] || { echo "it cannot read its folder" >&2; exit 1; }
if touch written 2>/dev/null; then echo "it can write to its folder" >&2; exit 1; fi
cat
"#;

const REACHES_THE_NETWORK: &str = r#"
python3 - <<'END'
import json, socket
try:
    socket.create_connection(("1.1.1.1", 443), 5).close()
    print(json.dumps({"network": True}))
except OSError:
    print(json.dumps({"network": False}))
END
"#;

/// Makes `script` the action `echo.say` of the data folder, started by `run`.
fn install(data_dir: &Path, run: &[&str], script: &str) {
    let dir = data_dir.join("extensions/echo");
    std::fs::create_dir_all(&dir).unwrap();
    let manifest = json!({
        "api": 0,
        "title": "Echo",
        "actions": { "say": { "description": "Says it", "run": run } },
    });
    std::fs::write(dir.join("extension.yaml"), manifest.to_string()).unwrap();
    std::fs::write(dir.join("say.sh"), script).unwrap();
}

async fn say(data_dir: &Path, network: bool, call: &ActionCall) -> Result<ActionOutcome, String> {
    let name = "echo.say".parse().unwrap();
    let ran = run_action(data_dir, network, &name, call, || Ok(()), pending()).await;
    ran.map_err(|err| format!("{err:#}"))
}

/// Makes `script` the `receive` program of the `echo` extension, started by `run`.
fn install_receive(data_dir: &Path, run: &[&str], script: &str) {
    let dir = data_dir.join("extensions/echo");
    std::fs::create_dir_all(&dir).unwrap();
    let manifest = json!({
        "api": 0,
        "title": "Echo",
        "credentials": [{ "key": "signing_secret", "label": "Signing secret" }],
        "webhook": { "signing": "slack-v0", "secret": "signing_secret" },
        "events": { "ping": { "description": "Pings" } },
        "receive": { "run": run },
    });
    std::fs::write(dir.join("extension.yaml"), manifest.to_string()).unwrap();
    std::fs::write(dir.join("receive.sh"), script).unwrap();
}

async fn recv(data_dir: &Path, input: &ReceiveInput) -> Result<Option<ReceivedEvent>, String> {
    let ran = run_receive(data_dir, &"echo".parse().unwrap(), input).await;
    ran.map_err(|err| format!("{err:#}"))
}

/// The containers that are there now, also one that has stopped and was not removed.
fn containers() -> Vec<String> {
    let docker = Command::new("docker").args(["ps", "-aq"]).output().unwrap();
    assert!(docker.status.success(), "docker ps failed");
    let ids = String::from_utf8(docker.stdout).unwrap();
    let mut ids: Vec<String> = ids.lines().map(str::to_string).collect();
    ids.sort();
    ids
}

/// Fails if a sandbox of an action is still there a few seconds after `what`.
async fn expect_no_sandbox_left(before: &[String], what: &str) {
    for _ in 0..10 {
        if containers() == before {
            return;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    panic!("a container is left after {what}: {:?}", containers());
}

/// About a minute and a half: the last part waits for the time limit.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "requires Docker and sandcrab/general:0.1.0"]
async fn an_action_runs_in_a_sandbox_that_holds_only_its_folder_and_is_gone_after() {
    assert!(
        std::env::var_os("POLVO_SANDBOX_COMMAND").is_none(),
        "POLVO_SANDBOX_COMMAND is set, so this would not use the real sandbox"
    );
    let tmp = tempfile::tempdir().unwrap();
    let data_dir = tmp.path().canonicalize().unwrap().join("data");
    let before = containers();

    // It starts in its folder, reads it and cannot write to it. It gets all of a long stdin
    // and its end, or `cat` would not end. The sandbox sends stdin in records of at most 64 KiB, and
    // `input` must stay under that as JSON, so the results of earlier steps make it longer.
    install(&data_dir, &["sh", "say.sh"], IN_ITS_FOLDER);
    let long = "0123456789".repeat(6_000);
    let earlier = "9876543210".repeat(14_000);
    let call = ActionCall {
        input: json!({ "text": long }),
        results: [("earlier".to_string(), earlier.clone())].into(),
        credentials: [("bot_token".to_string(), "xoxb-secret".to_string())].into(),
        ..ActionCall::default()
    };
    let ActionOutcome::Done(answer) = say(&data_dir, false, &call).await.unwrap() else {
        panic!("skipped");
    };
    assert_eq!(answer["input"]["text"], long);
    assert_eq!(answer["results"]["earlier"], earlier);
    assert_eq!(answer["credentials"]["bot_token"], "***");
    assert!(!data_dir.join("extensions/echo/written").exists());
    expect_no_sandbox_left(&before, "a normal end").await;
    println!("ok: in /extension, read-only, all of stdin and its end");

    // The network setting of the space decides.
    install(&data_dir, &["sh", "say.sh"], REACHES_THE_NETWORK);
    let off = say(&data_dir, false, &ActionCall::default()).await.unwrap();
    assert_eq!(off, ActionOutcome::Done(json!({ "network": false })));
    let on = say(&data_dir, true, &ActionCall::default()).await.unwrap();
    assert_eq!(on, ActionOutcome::Done(json!({ "network": true })));
    expect_no_sandbox_left(&before, "the network checks").await;
    println!("ok: no network when it is off, network when it is on");

    // A program that is not in the image fails with words, not with a panic or a hang.
    install(&data_dir, &["no-such-program"], "");
    let error = say(&data_dir, false, &ActionCall::default())
        .await
        .unwrap_err();
    assert_eq!(
        error,
        "echo.say failed: the program `no-such-program`, or something it needs to start, was \
         not found in the sandbox"
    );
    expect_no_sandbox_left(&before, "a missing program").await;
    println!("ok: a missing program says: {error}");

    // Too much output, from a program that never ends by itself: it has to be killed.
    install(&data_dir, &["sh", "say.sh"], "cat /dev/zero");
    let error = say(&data_dir, false, &ActionCall::default())
        .await
        .unwrap_err();
    assert!(error.contains("more than 1 MiB"), "{error}");
    expect_no_sandbox_left(&before, "too much output").await;
    println!("ok: stopped after 1 MiB");

    // Too long. This waits for the real minute.
    install(&data_dir, &["sh", "say.sh"], "sleep 600");
    let error = say(&data_dir, false, &ActionCall::default())
        .await
        .unwrap_err();
    assert!(error.contains("ran longer than 60 seconds"), "{error}");
    expect_no_sandbox_left(&before, "the time limit").await;
    println!("ok: stopped after a minute");

    // `receive`: starts in `/extension` read-only, gets only `{ headers, body }`, returns a
    // declared event or `null`.
    let receive_in_folder = r#"
[ "$(pwd)" = /extension ] || { echo "it started in $(pwd)" >&2; exit 1; }
[ -f extension.yaml ] || { echo "it cannot read its folder" >&2; exit 1; }
if touch written 2>/dev/null; then echo "it can write to its folder" >&2; exit 1; fi
exec python3 -c '
import json, sys
req = json.load(sys.stdin)
assert sorted(req.keys()) == ["body", "headers"], req.keys()
if req["body"] == "drop":
    print("null")
else:
    print(json.dumps({
        "event": "echo.ping",
        "id": "Ev1",
        "conversation": "C1:1",
        "from": "U1",
        "text": req["body"],
        "data": {"header": req["headers"].get("x-test")},
    }))
'
"#;
    install_receive(&data_dir, &["sh", "receive.sh"], receive_in_folder);
    let event = recv(
        &data_dir,
        &ReceiveInput {
            headers: BTreeMap::from([("x-test".to_string(), "ok".to_string())]),
            body: "hello".into(),
        },
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(event.event.to_string(), "echo.ping");
    assert_eq!(event.text, "hello");
    assert_eq!(event.data, json!({ "header": "ok" }));
    assert!(!event.restricted);
    assert!(!data_dir.join("extensions/echo/written").exists());
    let dropped = recv(
        &data_dir,
        &ReceiveInput {
            headers: BTreeMap::new(),
            body: "drop".into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(dropped, None);
    expect_no_sandbox_left(&before, "receive normal end").await;
    println!("ok: receive in /extension, read-only, gets headers and body, null drops");

    // `receive` always runs with the network off.
    let receive_network = r#"
python3 - <<'END'
import json, socket
try:
    socket.create_connection(("1.1.1.1", 443), 5).close()
    net = True
except OSError:
    net = False
print(json.dumps({
    "event": "echo.ping",
    "id": "EvNet",
    "conversation": "C1:1",
    "from": "U1",
    "text": "",
    "data": {"network": net},
}))
END
"#;
    install_receive(&data_dir, &["sh", "receive.sh"], receive_network);
    let net_event = recv(&data_dir, &ReceiveInput::default())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(net_event.data, json!({ "network": false }));
    expect_no_sandbox_left(&before, "receive network check").await;
    println!("ok: receive has no network");

    // `receive` stops after 64 KiB of stdout, even on an endless flood.
    install_receive(&data_dir, &["sh", "receive.sh"], "cat /dev/zero");
    let error = recv(&data_dir, &ReceiveInput::default()).await.unwrap_err();
    assert!(error.contains("more than 64 KiB"), "{error}");
    expect_no_sandbox_left(&before, "receive too much output").await;
    println!("ok: receive stopped after 64 KiB");

    // `receive` stops after 15 seconds.
    install_receive(&data_dir, &["sh", "receive.sh"], "sleep 600");
    let error = recv(&data_dir, &ReceiveInput::default()).await.unwrap_err();
    assert!(error.contains("ran longer than 15 seconds"), "{error}");
    expect_no_sandbox_left(&before, "receive time limit").await;
    println!("ok: receive stopped after 15 seconds");
}
