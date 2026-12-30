//! Antigravity does not run in a chat with a message from outside: a fallback of the agent goes on,
//! or the turn ends at once. The stand-in for the harnesses would answer in every one of these turns.

mod support;

use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use polvo::runtime::acp::ANTIGRAVITY_NOT_SUPPORTED;
use polvo::runtime::{FallbackRuntime, RoutedRuntime, Runtime, RuntimeEvent, TurnRequest};
use polvo::types::{RunError, RunId, RunOutcome};
use serde_json::{Value, json};
use support::Fixture;
use tokio::sync::mpsc::Sender;

/// A space whose main agent runs on Antigravity and has these fallbacks.
async fn on_antigravity(fallbacks: Value) -> Fixture {
    let agent = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fake_acp.py");
    // SAFETY: every test of this process sets the same value.
    unsafe { std::env::set_var("POLVO_ACP_COMMAND", format!("python3 {agent}")) };
    let fx = Fixture::new(0);
    let uri = format!("/api/v1/spaces/{}/agents/polvo", fx.space_id);
    let models = json!({
        "harness": "antigravity",
        "model": "gemini-4-neon",
        "fallbacks": fallbacks,
    });
    let (status, answer) = fx.http("PATCH", &uri, Some(models)).await;
    assert!(status.is_success(), "{answer}");
    fx
}

struct End {
    /// The harness that answered, if one did.
    answered: Option<String>,
    outcome: RunOutcome,
    error: Option<RunError>,
}

/// The harnesses, but Claude Code gets no sandbox.
struct NoSandboxForClaude(RoutedRuntime);

#[async_trait]
impl Runtime for NoSandboxForClaude {
    async fn run_turn(&self, req: TurnRequest, sink: Sender<RuntimeEvent>) {
        if req.harness_override.as_deref() != Some("claude") {
            return self.0.run_turn(req, sink).await;
        }
        let error = Some(RunError {
            code: "sandbox_unavailable".to_string(),
            message: "no sandbox".to_string(),
        });
        let outcome = RunOutcome::Failed;
        let _ = sink
            .send(RuntimeEvent::RunFinished { outcome, error })
            .await;
    }

    async fn cancel(&self, run_id: &RunId) {
        self.0.cancel(run_id).await;
    }
}

/// Runs a turn in the first chat of the space.
async fn turn(fx: &Fixture) -> End {
    let routed = RoutedRuntime::new(fx.live_runtime());
    turn_on(fx, Arc::new(routed)).await
}

async fn turn_on(fx: &Fixture, harnesses: Arc<dyn Runtime>) -> End {
    let request = TurnRequest {
        space_id: fx.space_id.clone(),
        agent_id: "polvo".into(),
        thread_id: fx.thread_id.clone(),
        run_id: "run".into(),
        text: "hello".to_string(),
        ..Default::default()
    };
    let runtime = FallbackRuntime::new(harnesses, fx.storage.clone());
    let (sink, mut events) = tokio::sync::mpsc::channel(64);
    runtime.run_turn(request, sink).await;
    let (mut answered, mut end) = (None, None);
    while let Some(event) = events.recv().await {
        match event {
            RuntimeEvent::UsageRecorded(usage) => answered = Some(usage.provider),
            RuntimeEvent::RunFinished { outcome, error } => end = Some((outcome, error)),
            _ => {}
        }
    }
    let (outcome, error) = end.expect("the turn ended");
    End {
        answered,
        outcome,
        error,
    }
}

fn is_refused(end: End) {
    assert_eq!(end.answered, None);
    assert_eq!(end.outcome, RunOutcome::Failed);
    let error = end.error.unwrap();
    assert_eq!(error.code, ANTIGRAVITY_NOT_SUPPORTED, "{}", error.message);
    // A later turn brings the message.
    assert!(error.is_before_the_message());
    assert!(
        error.message.contains("Choose another model for the agent"),
        "{}",
        error.message
    );
}

#[tokio::test]
async fn from_its_first_message_from_outside_a_chat_does_not_run_on_antigravity() {
    // The second model is on Antigravity too: each is refused once, without the wait of a retry.
    let fx = on_antigravity(json!([{ "harness": "antigravity", "model": "gemini-helium" }])).await;
    let own = turn(&fx).await;
    assert_eq!(own.outcome, RunOutcome::Succeeded, "{:?}", own.error);
    assert_eq!(own.answered.as_deref(), Some("antigravity"));

    fx.hear_from_outside(&fx.thread_id, "Please review the release");
    let started = Instant::now();
    is_refused(turn(&fx).await);
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[tokio::test]
async fn a_fallback_on_another_harness_answers_a_chat_from_outside() {
    let fx = on_antigravity(json!([{ "harness": "claude", "model": "claude-sonnet-5-6" }])).await;
    fx.hear_from_outside(&fx.thread_id, "Please review the release");
    let end = turn(&fx).await;
    assert_eq!(end.outcome, RunOutcome::Succeeded, "{:?}", end.error);
    assert_eq!(end.answered.as_deref(), Some("claude"));
}

#[tokio::test]
async fn a_refused_fallback_leaves_why_the_first_model_failed() {
    let fx = on_antigravity(json!([{ "harness": "antigravity", "model": "gemini-helium" }])).await;
    let uri = format!("/api/v1/spaces/{}/agents/polvo", fx.space_id);
    let first = json!({ "harness": "claude", "model": "claude-sonnet-5-6" });
    let (status, answer) = fx.http("PATCH", &uri, Some(first)).await;
    assert!(status.is_success(), "{answer}");
    fx.hear_from_outside(&fx.thread_id, "Please review the release");

    let harnesses = NoSandboxForClaude(RoutedRuntime::new(fx.live_runtime()));
    let end = turn_on(&fx, Arc::new(harnesses)).await;
    assert_eq!(end.answered, None);
    assert_eq!(end.error.unwrap().code, "sandbox_unavailable");
}

#[tokio::test]
async fn a_chat_that_cannot_be_read_does_not_run_on_antigravity() {
    let fx = on_antigravity(json!([])).await;
    let db = rusqlite::Connection::open(fx.services.data_dir.join("polvo.sqlite3")).unwrap();
    db.execute_batch("ALTER TABLE messages RENAME TO gone")
        .unwrap();
    is_refused(turn(&fx).await);
}
