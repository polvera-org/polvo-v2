//! A chat with a message from outside has a Claude folder of its own, and each of its turns gets a
//! token of the owner's sign-in. The sandbox that renews it is `fixtures/fake_claude_renewal.sh`.

mod support;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use polvo::oauth::{ClaudeToken, claude_token};
use polvo::runtime::acp::{
    AcpRuntime, AcpTurn, AfterFailure, SIGN_IN_ENDED, add_harness_of_turn, after_failure,
    run_host_turn, second_failure,
};
use polvo::runtime::turn_output::TurnOutput;
use polvo::runtime::{FallbackRuntime, Runtime, RuntimeEvent, TurnRequest};
use polvo::types::{RunError, RunId, RunOutcome, ThreadId};
use sandcrab_agent::engine::TurnOutcome;
use serde_json::json;
use support::{Fixture, add_claude_programs, save_claude_login};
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

    let (folder, token) = folder_of(&outside, "antigravity").await;
    assert_eq!(folder, shared.join("antigravity"));
    assert!(token.is_none());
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
    let (outcome, texts) = run(&turn.go_on(&session)).await;
    assert_eq!(outcome.unwrap(), TurnOutcome::Done);
    assert_eq!(texts, ["ACP: Go on."]);

    // Without its session it would do the work again, so it says nothing to the agent.
    let (outcome, texts) = run(&turn.go_on("sess_lost")).await;
    let error = second_failure(outcome.unwrap_err(), &token);
    assert_eq!(error.code, SIGN_IN_ENDED);
    assert!(texts.is_empty(), "{texts:?}");
    is_calm(&second_failure(ended().await, &token).message);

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
