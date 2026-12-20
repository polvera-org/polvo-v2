mod support;

use std::time::Duration;

use polvo::plans::drain_parent_resumes;
use polvo::storage::payload_hash;
use polvo::types::{NodeState, PlanRunSnapshot, RunOutcome};
use serde_json::json;
use support::{Fixture, node, plan, wait_until};

impl Fixture {
    fn parent_texts(&self) -> Vec<String> {
        self.storage
            .get_thread_snapshot(&self.space_id, &self.thread_id)
            .unwrap()
            .messages
            .into_iter()
            .map(|m| m.text)
            .collect()
    }

    fn resume_prompts(&self) -> Vec<String> {
        self.parent_texts()
            .into_iter()
            .filter(|text| text.contains("A delegated plan step finished."))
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
    wait_until(Duration::from_secs(5), || fx.resume_prompts().len() == 1).await;
    let prompt = &fx.resume_prompts()[0];
    assert!(prompt.contains("solo"));
    assert!(prompt.contains("Outcome: succeeded"));
    assert!(
        prompt.contains("Do not present a failed dependency or missing verification as success")
    );
    wait_until(Duration::from_secs(5), || {
        fx.storage
            .get_thread_snapshot(&fx.space_id, &fx.thread_id)
            .unwrap()
            .messages
            .iter()
            .any(|m| m.role == "assistant" && !m.text.trim().is_empty())
    })
    .await;
    drain_parent_resumes(&fx.turns, &fx.space_id, Some(&fx.thread_id));
    assert_eq!(fx.resume_prompts().len(), 1);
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
    assert!(fx.resume_prompts().is_empty());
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
    wait_until(Duration::from_secs(5), || fx.resume_prompts().len() == 1).await;
}
