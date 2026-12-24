//! Actions of extensions, in a stand-in for the sandbox that runs the program on the host.

use std::future::pending;
use std::path::Path;

use polvo::extensions::{ActionCall, ActionOutcome, run_action};
use serde_json::json;
use tempfile::TempDir;

/// A data folder with the extension `echo`, whose action `say` is `script` for `sh`.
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
        "actions": { "say": { "description": "Says it", "run": ["sh", "say.sh"] } },
    });
    std::fs::write(dir.join("extension.yaml"), manifest.to_string()).unwrap();
    std::fs::write(dir.join("say.sh"), script).unwrap();
    tmp
}

async fn say(data_dir: &Path, call: &ActionCall) -> Result<ActionOutcome, String> {
    let name = "echo.say".parse().unwrap();
    let ran = run_action(data_dir, false, &name, call, || Ok(()), pending()).await;
    ran.map_err(|err| format!("{err:#}"))
}

fn call_with_token() -> ActionCall {
    call_with_secret("xoxb-secret")
}

fn call_with_secret(secret: &str) -> ActionCall {
    ActionCall {
        credentials: [("bot_token".to_string(), secret.to_string())].into(),
        ..ActionCall::default()
    }
}

#[tokio::test]
async fn an_action_reads_one_json_object_and_answers_with_json() {
    // It runs in its own folder, and answers with what it read.
    let tmp = extension("test -f extension.yaml && cat");
    let call = ActionCall {
        input: json!({ "text": "Hello" }),
        event: json!({ "event": "slack.mention" }),
        results: [("answer".to_string(), "Done.".to_string())].into(),
        settings: json!({ "channel": "C1" }),
        credentials: Default::default(),
    };
    let answer = say(tmp.path(), &call).await.unwrap();
    assert_eq!(
        answer,
        ActionOutcome::Done(json!({
            "input": { "text": "Hello" },
            "event": { "event": "slack.mention" },
            "results": { "answer": "Done." },
            "settings": { "channel": "C1" },
            "credentials": {},
        }))
    );
}

#[tokio::test]
async fn an_action_may_skip_with_a_reason() {
    let tmp = extension(r#"echo '{"skip": "not a thread"}'"#);
    let answer = say(tmp.path(), &ActionCall::default()).await.unwrap();
    assert_eq!(answer, ActionOutcome::Skipped("not a thread".into()));
    // Only that one key is a skip: an answer may have a key of this name.
    let tmp = extension(r#"echo '{"skip": "x", "ts": 1}'"#);
    let answer = say(tmp.path(), &ActionCall::default()).await.unwrap();
    assert_eq!(answer, ActionOutcome::Done(json!({ "skip": "x", "ts": 1 })));
}

#[tokio::test]
async fn a_secret_is_masked_in_the_answer_and_in_the_error() {
    let tmp = extension("cat");
    let ActionOutcome::Done(answer) = say(tmp.path(), &call_with_token()).await.unwrap() else {
        panic!("skipped");
    };
    assert_eq!(answer["credentials"]["bot_token"], "***");

    let tmp = extension("echo 'token xoxb-secret is not valid' >&2; exit 1");
    let error = say(tmp.path(), &call_with_token()).await.unwrap_err();
    assert_eq!(error, "echo.say failed: token *** is not valid");
}

#[tokio::test]
async fn a_secret_that_json_writes_in_another_way_is_masked() {
    // A key in PEM has line breaks, and JSON writes them, a quote and a backslash with `\`.
    let pem = "-----BEGIN KEY-----\nab\"c\\d é\n-----END KEY-----";
    let tmp = extension("cat");
    let answer = say(tmp.path(), &call_with_secret(pem)).await.unwrap();
    let ActionOutcome::Done(answer) = answer else {
        panic!("skipped");
    };
    assert_eq!(answer["credentials"]["bot_token"], "***");

    // The program may write any character as `\u`, and a secret may be a key.
    let tmp = extension(r#"echo '{"said": "is xoxb-\u0073ecret", "xoxb-secret": 1}'"#);
    let answer = say(tmp.path(), &call_with_token()).await.unwrap();
    assert_eq!(
        answer,
        ActionOutcome::Done(json!({ "said": "is ***", "***": 1 }))
    );
}

#[tokio::test]
async fn a_secret_that_looks_like_json_does_not_change_the_answer() {
    let tmp = extension(r#"echo '{"skip": "skip it"}'"#);
    let answer = say(tmp.path(), &call_with_secret("skip")).await.unwrap();
    assert_eq!(answer, ActionOutcome::Skipped("*** it".into()));

    let tmp = extension(r#"echo '{"ok": true, "said": "true"}'"#);
    let answer = say(tmp.path(), &call_with_secret("true")).await.unwrap();
    assert_eq!(
        answer,
        ActionOutcome::Done(json!({ "ok": true, "said": "***" }))
    );

    // Too short to mask: the answer stays as it is, and stays JSON.
    for short in ["e", "\"", "{"] {
        let tmp = extension(r#"echo '{"posted": "here"}'"#);
        let answer = say(tmp.path(), &call_with_secret(short)).await.unwrap();
        assert_eq!(answer, ActionOutcome::Done(json!({ "posted": "here" })));
    }
}

#[tokio::test]
async fn a_long_error_is_masked_before_its_end_is_kept() {
    // The last 400 characters start in the middle of the secret.
    let tmp = extension("printf 'xoxb-secret%0395d' 0 >&2; exit 1");
    let error = say(tmp.path(), &call_with_token()).await.unwrap_err();
    assert_eq!(error, format!("echo.say failed: ***{}", "0".repeat(395)));
}

#[tokio::test]
async fn a_link_out_of_the_extensions_folder_is_refused() {
    use std::os::unix::fs::symlink;

    // The whole folder is somewhere else.
    let elsewhere = extension(r#"echo '{"ran": "outside"}'"#);
    let tmp = tempfile::tempdir().unwrap();
    let extensions = tmp.path().join("extensions");
    std::fs::create_dir_all(&extensions).unwrap();
    let outside = elsewhere.path().join("extensions/echo");
    symlink(&outside, extensions.join("echo")).unwrap();
    let error = say(tmp.path(), &ActionCall::default()).await.unwrap_err();
    assert_eq!(
        error,
        "extension echo: the folder is a link, and Polvo follows none in extensions/"
    );

    // Only the manifest is.
    std::fs::remove_file(extensions.join("echo")).unwrap();
    std::fs::create_dir(extensions.join("echo")).unwrap();
    let manifest = extensions.join("echo/extension.yaml");
    symlink(outside.join("extension.yaml"), &manifest).unwrap();
    let error = say(tmp.path(), &ActionCall::default()).await.unwrap_err();
    assert_eq!(
        error,
        "extension echo: extension.yaml is a link, and Polvo follows none in extensions/"
    );

    // A folder without a manifest is not a missing extension.
    std::fs::remove_file(&manifest).unwrap();
    let error = say(tmp.path(), &ActionCall::default()).await.unwrap_err();
    assert_eq!(error, "extension echo has no extension.yaml");
}

#[tokio::test]
async fn an_answer_that_is_not_json_or_is_too_long_fails() {
    let tmp = extension("echo posted");
    let error = say(tmp.path(), &ActionCall::default()).await.unwrap_err();
    assert!(
        error.starts_with("echo.say did not answer with JSON"),
        "{error}"
    );

    let tmp = extension("exit 3");
    let error = say(tmp.path(), &ActionCall::default()).await.unwrap_err();
    assert_eq!(
        error,
        "echo.say failed: it ended with an error and said nothing"
    );

    // It never ends by itself: the limit has to stop it.
    let tmp = extension("exec cat /dev/zero");
    let error = say(tmp.path(), &ActionCall::default()).await.unwrap_err();
    assert!(error.contains("more than 1 MiB"), "{error}");
}

/// The clock is paused, so the minute is over as soon as the test only waits for the program.
#[tokio::test(start_paused = true)]
async fn an_action_is_stopped_after_a_minute() {
    let tmp = extension("exec sleep 30");
    let error = say(tmp.path(), &ActionCall::default()).await.unwrap_err();
    assert!(error.contains("ran longer than 60 seconds"), "{error}");
}

#[tokio::test]
async fn an_action_or_an_extension_that_is_not_there_is_named() {
    let tmp = extension("cat");
    let run = |name: &str| {
        let name = name.parse().unwrap();
        let data_dir = tmp.path().to_path_buf();
        async move {
            let ran = run_action(
                &data_dir,
                false,
                &name,
                &ActionCall::default(),
                || Ok(()),
                pending(),
            )
            .await;
            ran.unwrap_err().to_string()
        }
    };
    assert_eq!(
        run("echo.shout").await,
        "extension echo has no action echo.shout"
    );
    assert_eq!(run("slack.post").await, "there is no extension slack");
}

#[test]
fn the_debug_text_of_a_call_names_the_secrets_and_does_not_hold_them() {
    let text = format!("{:?}", call_with_token());
    assert!(text.contains("bot_token"), "{text}");
    assert!(!text.contains("xoxb-secret"), "{text}");
}
