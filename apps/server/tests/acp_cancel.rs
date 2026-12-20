mod support;

use std::time::Duration;

use polvo::runtime::{RoutedRuntime, Runtime, RuntimeEvent, TurnRequest};
use polvo::types::RunOutcome;
use support::Fixture;

/// The only test in this file, because it sets an environment variable.
#[test]
fn a_cancelled_run_ends_as_cancelled_before_and_during_the_turn() {
    let fx = Fixture::new(0);
    let agent = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fake_acp.py");
    // SAFETY: no other thread of this process runs a test or reads the environment yet.
    unsafe { std::env::set_var("POLVO_ACP_COMMAND", format!("python3 {agent}")) };
    let runtime = RoutedRuntime::new(fx.live_runtime());

    // Runs a turn and returns its text, its tokens and how it ended.
    let turn = async |run_id: &str, harness: &str, text: &str, cancel_first: bool| {
        let request = TurnRequest {
            space_id: fx.space_id.clone(),
            agent_id: "polvo".into(),
            thread_id: fx.thread_id.clone(),
            run_id: run_id.into(),
            text: text.to_string(),
            harness_override: Some(harness.to_string()),
            ..TurnRequest::default()
        };
        if cancel_first {
            runtime.cancel(&run_id.into()).await;
        }
        let (sink, mut events) = tokio::sync::mpsc::channel(1);
        let watch = async {
            let (mut text, mut tokens) = (String::new(), 0);
            while let Some(event) = events.recv().await {
                match event {
                    RuntimeEvent::MessageDelta { .. } => runtime.cancel(&run_id.into()).await,
                    RuntimeEvent::MessageCompleted { text: whole, .. } => text = whole,
                    RuntimeEvent::UsageRecorded(usage) => tokens += usage.output_tokens,
                    RuntimeEvent::RunFinished { outcome, error } => {
                        assert!(error.is_none(), "{error:?}");
                        return (text, tokens, outcome);
                    }
                    _ => {}
                }
            }
            panic!("the run did not end");
        };
        tokio::join!(runtime.run_turn(request, sink), watch).1
    };

    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let before = turn("before", "claude", "wait", true).await;
        assert_eq!(before, (String::new(), 0, RunOutcome::Cancelled));
        let crab = turn("crab", "crab", "wait", true).await;
        assert_eq!(crab, (String::new(), 0, RunOutcome::Cancelled));
        let during = turn("during", "claude", "wait", false).await;
        assert_eq!(during, ("Working".to_string(), 7, RunOutcome::Cancelled));
        let stubborn = turn("stubborn", "claude", "ignore the cancel", false).await;
        assert_eq!(stubborn, ("Working".to_string(), 0, RunOutcome::Cancelled));
        let stuck = turn("stuck", "claude", "stop reading", false);
        let stuck = tokio::time::timeout(Duration::from_secs(20), stuck).await;
        assert_eq!(
            stuck.expect("the run ends although the agent reads nothing"),
            ("Working".to_string(), 0, RunOutcome::Cancelled)
        );
    });
}
