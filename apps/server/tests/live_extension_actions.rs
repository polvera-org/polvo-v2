//! Actions of extensions in the real sandbox. The other tests of actions use a stand-in.

use std::future::pending;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use polvo::extensions::{ActionCall, ActionOutcome, run_action};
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
    // and its end, or `cat` would not end.
    install(&data_dir, &["sh", "say.sh"], IN_ITS_FOLDER);
    let long = "0123456789".repeat(20_000);
    let call = ActionCall {
        input: json!({ "text": long }),
        credentials: [("bot_token".to_string(), "xoxb-secret".to_string())].into(),
        ..ActionCall::default()
    };
    let ActionOutcome::Done(answer) = say(&data_dir, false, &call).await.unwrap() else {
        panic!("skipped");
    };
    assert_eq!(answer["input"]["text"], long);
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
    assert!(error.starts_with("echo.say failed: "), "{error}");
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
}
