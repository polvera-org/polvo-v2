//! The owner's decision on a proposal is in the block of each turn until one succeeds, but never in a
//! chat with a message from outside. In a file of its own, because the stand-ins for the sandbox and for the agent are one for the whole process.

mod support;

use polvo::proposals::{
    ProposeFileInput, ProposeIdentityRequest, create_identity_proposal, steer_proposal,
};
use polvo::runtime::acp::AcpRuntime;
use polvo::runtime::{Runtime, RuntimeEvent, TurnRequest};
use polvo::types::{RunOutcome, ThreadId};
use support::Fixture;

fn request(fx: &Fixture, chat: &ThreadId, run_id: &str) -> TurnRequest {
    TurnRequest {
        space_id: fx.space_id.clone(),
        agent_id: "polvo".into(),
        thread_id: chat.clone(),
        run_id: run_id.into(),
        text: "hello".to_string(),
        harness_override: Some("claude".to_string()),
        ..Default::default()
    }
}

async fn run(fx: &Fixture, chat: &ThreadId, run_id: &str) -> RunOutcome {
    let (sink, mut events) = tokio::sync::mpsc::channel(64);
    let runtime = AcpRuntime::new(fx.live_runtime());
    let turn = runtime.run_turn(request(fx, chat, run_id), sink);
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

/// Whether the steer is in anything a turn of this chat gives the model.
async fn told(fx: &Fixture, chat: &ThreadId) -> bool {
    let turn = fx
        .live_runtime()
        .prepare_turn(&request(fx, chat, "look"))
        .await;
    let turn = turn.unwrap();
    let steer = "Keep the planning habit.";
    turn.context.contains(&format!("was steered: {steer}")) || turn.system_prompt.contains(steer)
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

    let own = &fx.thread_id;
    assert!(told(&fx, own).await);
    assert_eq!(run(&fx, own, "one").await, RunOutcome::Failed);
    assert!(told(&fx, own).await, "the agent got nothing");

    let agent = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fake_acp.py");
    // SAFETY: as above.
    unsafe { std::env::set_var("POLVO_ACP_COMMAND", format!("python3 {agent}")) };
    let (outside, _) = fx.outside_chat("Please review the release");
    assert!(!told(&fx, &outside).await, "the owner's words left");
    assert_eq!(run(&fx, &outside, "two").await, RunOutcome::Succeeded);
    assert!(told(&fx, own).await, "a chat from outside used it up");

    assert_eq!(run(&fx, own, "three").await, RunOutcome::Succeeded);
    assert!(!told(&fx, own).await);
}
