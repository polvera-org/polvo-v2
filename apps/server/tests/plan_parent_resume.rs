mod support;

use std::time::Duration;

use polvo::plans::drain_parent_resumes;
use polvo::storage::payload_hash;
use polvo::types::{
    AttemptState, MessageRecord, MessageRole, NodeState, PlanRunSnapshot, RunOutcome,
};
use serde_json::json;
use support::{Fixture, node, plan, wait_until};

impl Fixture {
    fn parent_messages(&self) -> Vec<MessageRecord> {
        self.storage
            .get_thread_snapshot(&self.space_id, &self.thread_id)
            .unwrap()
            .messages
    }

    /// The results of teammates in the parent chat.
    fn results(&self) -> Vec<MessageRecord> {
        self.parent_messages()
            .into_iter()
            .filter(|m| m.role == MessageRole::Teammate)
            .collect()
    }

    /// The main agent's replies. The scripted agent repeats the prompt it got.
    fn replies(&self) -> Vec<String> {
        self.parent_messages()
            .into_iter()
            .filter(|m| m.role == MessageRole::Assistant && !m.text.trim().is_empty())
            .map(|m| m.text)
            .collect()
    }
}

fn dispatch(fx: &Fixture, operation_id: &str) -> PlanRunSnapshot {
    fx.add_agent("ada", "Ada");
    let nodes = vec![node("solo", "ada", "Finish me", &[])];
    fx.dispatch(plan(fx, operation_id, nodes)).unwrap()
}

#[tokio::test]
async fn child_completion_resumes_parent_once_with_the_result() {
    let fx = Fixture::new(20);
    let run = dispatch(&fx, "op_resume");
    wait_until(Duration::from_secs(5), || {
        fx.snapshot(&run.plan_run_id).nodes[0].state == NodeState::Succeeded
    })
    .await;
    wait_until(Duration::from_secs(5), || fx.results().len() == 1).await;
    // The chat shows the teammate's reply, from the teammate's chat, and no prompt.
    let result = &fx.results()[0];
    let child = fx.snapshot(&run.plan_run_id).nodes[0]
        .child_thread_id
        .clone();
    assert_eq!(result.from_thread_id, child);
    assert_eq!(result.step_outcome, Some(AttemptState::Succeeded));
    assert!(
        result.text.contains("Scripted reply complete"),
        "{}",
        result.text
    );
    assert!(!result.text.contains("A delegated plan step finished."));
    // The main agent gets the reply inside the prompt that says what to do with it.
    let finished = |text: &String| text.ends_with("Scripted reply complete.");
    wait_until(Duration::from_secs(5), || fx.replies().iter().any(finished)).await;
    let prompt = &fx.replies()[0];
    assert!(prompt.contains("solo"));
    assert!(prompt.contains("Outcome: succeeded"));
    assert!(
        prompt.contains("Do not present a failed dependency or missing verification as success")
    );
    drain_parent_resumes(&fx.turns, &fx.space_id, Some(&fx.thread_id));
    assert_eq!(fx.results().len(), 1);
}

#[tokio::test]
async fn busy_parent_thread_delays_resume_until_the_active_run_finishes() {
    let fx = Fixture::new(20);
    let hash = payload_hash(&json!({ "text": "hold parent" }));
    let held = fx
        .storage
        .enqueue_send(
            &fx.space_id,
            "owner",
            &"hold-parent".into(),
            &fx.thread_id,
            "hold parent",
            &hash,
        )
        .unwrap();
    let run = dispatch(&fx, "op_busy_resume");
    wait_until(Duration::from_secs(5), || {
        fx.snapshot(&run.plan_run_id).nodes[0].state == NodeState::Succeeded
    })
    .await;
    assert!(fx.results().is_empty());
    assert_eq!(
        fx.storage
            .list_unresumed_plan_notifications(Some(&fx.space_id), Some(&fx.thread_id))
            .unwrap()
            .len(),
        1
    );
    fx.storage
        .record_run_finished(
            &fx.space_id,
            &fx.thread_id,
            &held.ack.run_id,
            RunOutcome::Succeeded,
            None,
        )
        .unwrap();
    drain_parent_resumes(&fx.turns, &fx.space_id, Some(&fx.thread_id));
    wait_until(Duration::from_secs(5), || fx.results().len() == 1).await;
}
