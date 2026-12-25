//! A turn of Claude Code or Antigravity whose sandbox cannot start says so, and not that the
//! harness failed: the next turn then brings its message. In a file of its own, because the
//! stand-in for the sandbox is one for the whole process.

mod support;

use polvo::runtime::acp::AcpRuntime;
use polvo::runtime::{Runtime, RuntimeEvent, TurnRequest};
use support::Fixture;

#[tokio::test]
async fn a_turn_without_a_sandbox_ended_before_the_agent_got_its_message() {
    // SAFETY: the only test of this process.
    unsafe { std::env::set_var("POLVO_SANDBOX_COMMAND", "/no/such/program") };
    let fx = Fixture::new(0);
    let request = TurnRequest {
        space_id: fx.space_id.clone(),
        agent_id: "polvo".into(),
        thread_id: fx.thread_id.clone(),
        run_id: "run".into(),
        text: "hello".to_string(),
        harness_override: Some("claude".to_string()),
        ..Default::default()
    };
    let (sink, mut events) = tokio::sync::mpsc::channel(64);
    let runtime = AcpRuntime::new(fx.live_runtime());
    runtime.run_turn(request, sink).await;

    let mut error = None;
    while let Some(event) = events.recv().await {
        if let RuntimeEvent::RunFinished { error: why, .. } = event {
            error = why;
        }
    }
    let error = error.expect("the turn failed");
    assert_eq!(error.code, "sandbox_unavailable", "{}", error.message);
    assert!(error.is_before_the_message());
}
