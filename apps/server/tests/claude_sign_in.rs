//! A chat with a message from outside has a Claude folder of its own, and each of its turns gets a
//! token of the owner's sign-in. The sandbox that renews it is `fixtures/fake_claude_renewal.sh`.

mod support;

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use polvo::oauth::{ClaudeToken, claude_token};
use polvo::runtime::acp::{
    AcpRuntime, AcpTurn, AfterFailure, SIGN_IN_ENDED, add_harness_of_turn, after_failure,
    run_host_turn, run_sandbox_turn, second_failure,
};
use polvo::runtime::turn_output::TurnOutput;
use polvo::runtime::{FallbackRuntime, Runtime, RuntimeEvent, TurnRequest};
use polvo::types::{RunError, RunId, RunOutcome, ThreadId};
use sandcrab_agent::engine::TurnOutcome;
use sandcrab_core::testing::FakeBackend;
use sandcrab_sdk::{SandboxConfig, Sandcrab};
use serde_json::json;
use support::arms::write_template;
use support::programs::Programs;
use support::{Fixture, add_claude_programs, save_claude_login, wait_until};
use tokio::process::Command;
use tokio::sync::{mpsc, watch};

/// A data folder with a sign-in, and what its next renewal does.
fn data(seconds_left: i64, next: &str) -> tempfile::TempDir {
    let data = tempfile::TempDir::new().unwrap();
    prepare(data.path(), seconds_left, next);
    data
}

fn prepare(data_dir: &Path, seconds_left: i64, next: &str) {
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/fake_claude_renewal.sh"
    );
    // SAFETY: every test of this process sets the same value.
    unsafe { std::env::set_var("POLVO_SANDBOX_COMMAND", fixture) };
    save_claude_login(data_dir, "first-token", seconds_left);
    std::fs::write(data_dir.join("next"), next).unwrap();
}

fn renewals(data_dir: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(data_dir.join("renewals")).unwrap_or_default();
    text.lines().map(ToString::to_string).collect()
}

async fn token(data_dir: &Path) -> Result<String, String> {
    let token = claude_token(data_dir).await;
    token
        .map(|token| token.secret().to_string())
        .map_err(|error| format!("{error:#}"))
}

fn is_calm(message: &str) {
    assert!(
        message.contains("sign in to Claude Code again"),
        "{message}"
    );
    assert!(!message.contains("-token"), "{message}");
}

#[tokio::test]
async fn only_a_chat_with_a_message_from_outside_has_its_own_claude_folder() {
    let fx = Fixture::new(0);
    let data_dir = &fx.services.data_dir;
    prepare(data_dir, 3600, "refuse");
    let (outside, _) = fx.outside_chat("Please review the release");
    let folder_of = async |chat: &ThreadId, harness: &str| -> (PathBuf, Option<ClaudeToken>) {
        let request = TurnRequest {
            space_id: fx.space_id.clone(),
            agent_id: "polvo".into(),
            thread_id: chat.clone(),
            run_id: "look".into(),
            ..Default::default()
        };
        let mut env = fx.live_runtime().prepare_turn(&request).await.unwrap().env;
        let token = add_harness_of_turn(data_dir, harness, &mut env).await;
        assert!(!format!("{env:?}").contains("-token"), "{env:?}");
        let guest = PathBuf::from(format!("/auth/{harness}"));
        let mounts = env.sandbox.mounts.iter();
        let folders: Vec<_> = mounts.filter(|m| m.guest_path == guest).collect();
        assert_eq!(folders.len(), 1);
        (folders[0].host_path.clone(), token.unwrap())
    };
    let shared = data_dir.canonicalize().unwrap().join("oauth");

    let (folder, token) = folder_of(&fx.thread_id, "claude").await;
    assert_eq!(folder, shared.join("claude"));
    assert!(token.is_none());

    let (folder, token) = folder_of(&outside, "claude").await;
    assert!(!folder.starts_with(&shared), "{}", folder.display());
    assert_eq!(token.unwrap().secret(), "first-token");
    let files: Vec<_> = (std::fs::read_dir(&folder).unwrap())
        .map(|file| file.unwrap().file_name())
        .collect();
    assert_eq!(files, ["settings.json"]);
}

#[tokio::test]
async fn a_token_with_more_than_five_minutes_left_is_used_as_it_is() {
    let data = data(320, "renew");
    assert_eq!(token(data.path()).await.unwrap(), "first-token");
    assert!(renewals(data.path()).is_empty());
}

#[tokio::test]
async fn turns_that_start_together_renew_the_token_once() {
    let data = data(280, "renew");
    let (one, two, three) =
        tokio::join!(token(data.path()), token(data.path()), token(data.path()));
    for token in [one, two, three] {
        assert_eq!(token.unwrap(), "second-token");
    }
    let renewals = renewals(data.path());
    assert_eq!(renewals.len(), 1, "{renewals:?}");
    assert!(renewals[0].ends_with("-- /opt/polvo/bin/claude plugin list"));
}

#[tokio::test]
async fn a_renewal_runs_to_its_end_when_nobody_waits_for_it() {
    let data = data(-60, "renew");
    let stopped = tokio::time::timeout(Duration::from_millis(400), token(data.path())).await;
    assert!(stopped.is_err());
    // The next one finds the token of the first.
    assert_eq!(token(data.path()).await.unwrap(), "second-token");
    assert_eq!(renewals(data.path()).len(), 1);
}

#[tokio::test]
async fn a_token_that_another_process_renews_is_waited_for() {
    let data = data(-60, "elsewhere");
    assert_eq!(token(data.path()).await.unwrap(), "second-token");
}

#[tokio::test]
async fn a_token_that_was_not_renewed_is_used_while_it_lasts() {
    let data = data(120, "nothing");
    assert_eq!(token(data.path()).await.unwrap(), "first-token");
}

#[tokio::test]
async fn a_sign_in_that_was_refused_is_not_waited_for() {
    let data = data(-60, "refuse");
    // Another test may be renewing, and one at a time does.
    let refused = tokio::time::timeout(Duration::from_secs(20), token(data.path())).await;
    is_calm(&refused.expect("it waited").unwrap_err());
}

#[tokio::test]
async fn without_a_sign_in_the_turn_fails_before_the_agent_gets_its_message() {
    let fx = Fixture::new(0);
    let data_dir = &fx.services.data_dir;
    prepare(data_dir, -60, "refuse");
    add_claude_programs(data_dir, "", "");
    let (outside, _) = fx.outside_chat("Please review the release");
    let request = TurnRequest {
        space_id: fx.space_id.clone(),
        agent_id: "polvo".into(),
        thread_id: outside,
        run_id: "run".into(),
        harness_override: Some("claude".to_string()),
        ..Default::default()
    };
    let (sink, mut events) = mpsc::channel(64);
    AcpRuntime::new(fx.live_runtime())
        .run_turn(request, sink)
        .await;
    let mut end = None;
    while let Some(event) = events.recv().await {
        if let RuntimeEvent::RunFinished { error, .. } = event {
            end = error;
        }
    }
    let error = end.expect("the turn failed");
    assert!(error.is_before_the_message(), "{}", error.code);
    is_calm(&error.message);
}

const FAKE: [&str; 2] = [
    "python3",
    concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fake_acp.py"),
];

/// Runs a turn, or the rest of one, with an agent that has no model. Returns what it said too.
async fn run(turn: &AcpTurn<'_>) -> (anyhow::Result<TurnOutcome>, Vec<String>) {
    let request = TurnRequest::default();
    let (sink, mut events) = mpsc::channel(256);
    let mut output = TurnOutput::new(&request, "claude", "work", &sink);
    let (_cancel, mut never) = watch::channel(false);
    let outcome = run_host_turn(&FAKE.map(String::from), turn, &mut never, &mut output).await;
    drop(sink);
    let mut texts = Vec::new();
    while let Some(event) = events.recv().await {
        if let RuntimeEvent::MessageCompleted { text, .. } = event {
            texts.push(text);
        }
    }
    (outcome, texts)
}

#[tokio::test]
async fn a_turn_whose_token_ended_goes_on_in_its_session_once() {
    let data = data(3600, "renew");
    let first = claude_token(data.path()).await.unwrap();
    let run_id = RunId::from("run");
    let turn = AcpTurn {
        cwd: ".",
        system_prompt: "system",
        context: "<context>now</context>",
        text: &|_| "end the sign-in".to_string(),
        resume_session: None,
        must_resume: false,
        model: "test",
        mcp_servers: &json!([]),
        run_id: &run_id,
        steers: &Default::default(),
        token: Some(&first),
    };
    let (_cancel, mut never) = watch::channel(false);
    let ended = async || run(&turn).await.0.unwrap_err();

    // The model refused a token that has time left, so there is nothing to renew.
    let after = after_failure(data.path(), ended().await, &first, &mut never).await;
    let AfterFailure::Failed(error) = after else {
        panic!("it went on with the same token");
    };
    assert_eq!(error.code, SIGN_IN_ENDED);
    is_calm(&error.message);

    save_claude_login(data.path(), "first-token", 200);
    let after = after_failure(data.path(), ended().await, &first, &mut never).await;
    let AfterFailure::GoOn { session, token } = after else {
        panic!("it did not go on");
    };
    assert_eq!(token.secret(), "second-token");
    let (outcome, texts) = run(&turn.go_on(&session, &token)).await;
    assert_eq!(outcome.unwrap(), TurnOutcome::Done);
    assert_eq!(texts, ["ACP: Go on."]);

    // Without its session it would do the work again, so it says nothing to the agent.
    let (outcome, texts) = run(&turn.go_on("sess_lost", &token)).await;
    let error = second_failure(outcome.unwrap_err(), &token);
    assert_eq!(error.code, SIGN_IN_ENDED);
    assert!(texts.is_empty(), "{texts:?}");
    is_calm(&second_failure(ended().await, &token).message);

    // Without a word after it, the line that the sign-in ended would be the answer.
    let (outcome, texts) = run(&turn.go_on("sess_silent", &token)).await;
    let error = second_failure(outcome.unwrap_err(), &token);
    assert_eq!(error.code, SIGN_IN_ENDED);
    assert!(
        error.message.contains("gave no answer"),
        "{}",
        error.message
    );
    assert!(texts.is_empty(), "{texts:?}");

    // Another failure is none of the sign-in, and its text does not show the token.
    let other = anyhow::anyhow!("it said first-token");
    let after = after_failure(data.path(), other, &first, &mut never).await;
    let AfterFailure::Failed(error) = after else {
        panic!("it went on");
    };
    assert_eq!(
        (error.code.as_str(), error.message.as_str()),
        ("acp_unavailable", "it said …")
    );
}

/// The error output of an agent that ends with it, as the error of its turn has it.
async fn explained(stderr: &str, token: Option<&ClaudeToken>) -> String {
    let run_id = RunId::from("run");
    let turn = AcpTurn {
        cwd: ".",
        system_prompt: "system",
        context: "<context>now</context>",
        text: &|_| format!("crash: {stderr}"),
        resume_session: None,
        must_resume: false,
        model: "test",
        mcp_servers: &json!([]),
        run_id: &run_id,
        steers: &Default::default(),
        token,
    };
    let error = format!("{:#}", run(&turn).await.0.unwrap_err());
    let (_, end) = error.split_once("Its error output ends with: ").unwrap();
    end.to_string()
}

#[tokio::test]
async fn an_error_shows_no_part_of_the_token() {
    let data = data(3600, "renew");
    let token = claude_token(data.path()).await.unwrap();
    // The last 1000 characters start in the middle of the token.
    let rest = "x".repeat(995);
    let end = explained(&format!("it said first-token{rest}"), Some(&token)).await;
    assert_eq!(end, format!("t said …{rest}")[3..]);
    // What the sandbox kept starts there already.
    let end = explained("t-token refused, first-token too", Some(&token)).await;
    assert_eq!(end, "… refused, … too");
    assert_eq!(
        explained("no space left", Some(&token)).await,
        "…o space left"
    );
    assert_eq!(explained("t-token", None).await, "t-token");
}

/// Ends the sign-in of a turn in a sandbox in memory.
async fn sign_in_ends_in_a_sandbox(token: Option<&ClaudeToken>) -> anyhow::Error {
    let folder = tempfile::TempDir::new().unwrap();
    write_template(folder.path());
    let programs = Programs::new(FakeBackend::shared_kernel(), folder.path());
    let sandcrab = Sandcrab::builder()
        .backend(programs)
        .templates_dir(folder.path())
        .state_dir(folder.path().join("state"))
        .build()
        .unwrap();
    let sandbox = sandcrab
        .spawn(SandboxConfig::from_template("general"))
        .await
        .unwrap();
    let run_id = RunId::from("run");
    let turn = AcpTurn {
        cwd: "/",
        system_prompt: "system",
        context: "<context>now</context>",
        text: &|_| "end the sign-in: the login is too old".to_string(),
        resume_session: None,
        must_resume: false,
        model: "test",
        mcp_servers: &json!([]),
        run_id: &run_id,
        steers: &Default::default(),
        token,
    };
    let request = TurnRequest::default();
    let (sink, _events) = mpsc::channel(256);
    let mut output = TurnOutput::new(&request, "claude", "work", &sink);
    let (_cancel, mut never) = watch::channel(false);
    let agent = ["/usr/bin/env", FAKE[0], FAKE[1]].map(String::from);
    let variables = Default::default();
    let ended = run_sandbox_turn(&sandbox, &agent, &variables, &turn, &mut never, &mut output);
    let error = ended.await.unwrap_err();
    sandbox.destroy().await.unwrap();
    error
}

#[tokio::test]
async fn a_turn_without_a_token_says_what_its_agent_said_last() {
    let error = sign_in_ends_in_a_sandbox(None).await;
    assert_eq!(
        format!("{error:#}"),
        "Authentication required. Its error output ends with: : the login is too old"
    );
}

#[tokio::test]
async fn a_turn_with_a_token_can_go_on_when_its_agent_has_stopped() {
    let data = data(3600, "renew");
    let first = claude_token(data.path()).await.unwrap();
    save_claude_login(data.path(), "first-token", 200);
    let error = sign_in_ends_in_a_sandbox(Some(&first)).await;
    let (_cancel, mut never) = watch::channel(false);
    let after = after_failure(data.path(), error, &first, &mut never).await;
    assert!(matches!(after, AfterFailure::GoOn { .. }));
}

#[tokio::test]
async fn a_service_manager_does_not_cut_a_renewal() {
    polvo_renews_before_it_leaves("-TERM").await;
}

#[tokio::test]
async fn ctrl_c_does_not_cut_a_renewal() {
    polvo_renews_before_it_leaves("-INT").await;
}

/// Gives the signal to a server while it renews the token of a turn.
async fn polvo_renews_before_it_leaves(signal: &str) {
    let fx = Fixture::new(0);
    let data_dir = &fx.services.data_dir;
    prepare(data_dir, -60, "renew");
    add_claude_programs(data_dir, "", "");
    let uri = format!("/api/v1/spaces/{}/agents/polvo", fx.space_id);
    let (status, answer) = fx
        .http("PATCH", &uri, Some(json!({ "harness": "claude" })))
        .await;
    assert!(status.is_success(), "{answer}");
    let (outside, _) = fx.outside_chat("Please review the release");
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = free.local_addr().unwrap().port();
    drop(free);
    let mut server = Command::new(env!("CARGO_BIN_EXE_polvo"))
        .args(["serve", "--no-open", "--port", &port.to_string()])
        .arg("--data-dir")
        .arg(data_dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let answers = || std::net::TcpStream::connect(("127.0.0.1", port)).is_ok();
    wait_until(Duration::from_secs(20), answers).await;
    // The turn of this message needs a new token.
    let key = std::fs::read_to_string(data_dir.join("install.key")).unwrap();
    let message = json!({
        "v": 1,
        "command": "send",
        "space_id": fx.space_id,
        "thread_id": outside,
        "request_id": "go",
        "text": "Go on",
    });
    let send = format!(
        "http://127.0.0.1:{port}/api/v1/spaces/{}/commands",
        fx.space_id
    );
    let sent = reqwest::Client::new()
        .post(send)
        .bearer_auth(key.trim())
        .json(&message)
        .send()
        .await
        .unwrap();
    assert!(sent.status().is_success(), "{}", sent.text().await.unwrap());
    wait_until(Duration::from_secs(20), || !renewals(data_dir).is_empty()).await;
    let pid = server.id().unwrap().to_string();
    let told = Command::new("kill").args([signal, &pid]).status().await;
    assert!(told.unwrap().success());
    let left = tokio::time::timeout(Duration::from_secs(10), server.wait()).await;
    let login = data_dir.join("oauth/claude/.credentials.json");
    let login = std::fs::read_to_string(login).unwrap();
    assert!(login.contains("second-token"), "{signal}: {login}");
    assert!(left.expect("it leaves").unwrap().success(), "{signal}");
}

#[tokio::test]
async fn a_stop_ends_the_wait_for_a_new_token() {
    let data = data(3600, "renew");
    let first = claude_token(data.path()).await.unwrap();
    let run_id = RunId::from("run");
    let turn = AcpTurn {
        cwd: ".",
        system_prompt: "system",
        context: "<context>now</context>",
        text: &|_| "end the sign-in".to_string(),
        resume_session: None,
        must_resume: false,
        model: "test",
        mcp_servers: &json!([]),
        run_id: &run_id,
        steers: &Default::default(),
        token: Some(&first),
    };
    let error = run(&turn).await.0.unwrap_err();
    let (_cancel, mut stopped) = watch::channel(true);
    let after = after_failure(data.path(), error, &first, &mut stopped).await;
    assert!(matches!(after, AfterFailure::Stopped));
}

struct SignInEnds(AtomicUsize);

#[async_trait::async_trait]
impl Runtime for SignInEnds {
    async fn run_turn(&self, _req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>) {
        self.0.fetch_add(1, Ordering::SeqCst);
        let error = Some(RunError {
            code: SIGN_IN_ENDED.to_string(),
            message: "ended".to_string(),
        });
        let outcome = RunOutcome::Failed;
        let end = RuntimeEvent::RunFinished { outcome, error };
        sink.send(end).await.unwrap();
    }

    async fn cancel(&self, _run_id: &RunId) {}
}

#[tokio::test]
async fn a_turn_whose_sign_in_ended_is_not_started_again_with_the_same_model() {
    let fx = Fixture::new(0);
    let uri = format!("/api/v1/spaces/{}/agents/polvo", fx.space_id);
    let models = json!({
        "harness": "claude",
        "fallbacks": [{ "harness": "crab", "model": "second-model" }],
    });
    let (status, answer) = fx.http("PATCH", &uri, Some(models)).await;
    assert!(status.is_success(), "{answer}");
    let tries = Arc::new(SignInEnds(AtomicUsize::new(0)));
    let request = TurnRequest {
        space_id: fx.space_id.clone(),
        agent_id: "polvo".into(),
        thread_id: fx.thread_id.clone(),
        run_id: "run".into(),
        ..Default::default()
    };
    let (sink, _events) = mpsc::channel(64);
    let runtime = FallbackRuntime::new(tries.clone(), fx.storage.clone());
    runtime.run_turn(request, sink).await;
    // Once with each model.
    assert_eq!(tries.0.load(Ordering::SeqCst), 2);
}
