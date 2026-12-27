//! The owner's decision on a proposal is in the block of each turn until one succeeds. In a file of
//! its own, because the stand-ins for the sandbox and for the agent are one for the whole process.

mod support;

use polvo::proposals::{
    ProposeFileInput, ProposeIdentityRequest, create_identity_proposal, steer_proposal,
};
use polvo::runtime::acp::AcpRuntime;
use polvo::runtime::{Runtime, RuntimeEvent, TurnRequest};
use polvo::types::RunOutcome;
use support::Fixture;

fn request(fx: &Fixture, run_id: &str) -> TurnRequest {
    TurnRequest {
        space_id: fx.space_id.clone(),
        agent_id: "polvo".into(),
        thread_id: fx.thread_id.clone(),
        run_id: run_id.into(),
        text: "hello".to_string(),
        harness_override: Some("claude".to_string()),
        ..Default::default()
    }
}

async fn run(fx: &Fixture, run_id: &str) -> RunOutcome {
    let (sink, mut events) = tokio::sync::mpsc::channel(64);
    let runtime = AcpRuntime::new(fx.live_runtime());
    let turn = runtime.run_turn(request(fx, run_id), sink);
    let outcome = async {
        let mut finished = None;
        while let Some(event) = events.recv().await {
            if let RuntimeEvent::RunFinished { outcome, .. } = event {
                finished = Some(outcome);
            }
        }
        finished.expect("the turn ended")
    };
    tokio::join!(turn, outcome).1
}

async fn told(fx: &Fixture) -> bool {
    let turn = fx.live_runtime().prepare_turn(&request(fx, "look")).await;
    turn.unwrap()
        .context
        .contains("was steered: Keep the planning habit.")
}

#[tokio::test]
async fn a_decision_is_told_until_a_turn_succeeds() {
    // SAFETY: the only test of this process.
    unsafe { std::env::set_var("POLVO_SANDBOX_COMMAND", "/no/such/program") };
    let fx = Fixture::new(0);
    let soul = ProposeFileInput {
        path: "SOUL.md".to_string(),
        content: "# Polvo\nSteer me.\n".to_string(),
    };
    let (proposal, _) = create_identity_proposal(&ProposeIdentityRequest {
        storage: &fx.storage,
        space_id: &fx.space_id,
        space_root: &fx.space_dir,
        agent_id: &"polvo".into(),
        thread_id: None,
        run_id: None,
        reason: "Tighten standing instructions",
        files: &[soul],
    })
    .unwrap();
    let feedback = "Keep the planning habit.";
    steer_proposal(&fx.storage, &fx.space_id, &proposal.id, feedback).unwrap();

    assert!(told(&fx).await);
    assert_eq!(run(&fx, "one").await, RunOutcome::Failed);
    assert!(told(&fx).await, "the agent got nothing");

    let agent = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fake_acp.py");
    // SAFETY: as above.
    unsafe { std::env::set_var("POLVO_ACP_COMMAND", format!("python3 {agent}")) };
    assert_eq!(run(&fx, "two").await, RunOutcome::Succeeded);
    assert!(!told(&fx).await);
}
