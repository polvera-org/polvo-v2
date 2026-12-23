mod support;

use std::sync::Arc;
use std::time::Duration;

use http::StatusCode;
use polvo::delegation::TURN_HOOKS;
use polvo::plans::{reconcile_interrupted_plans, schedule_ready_work};
use polvo::runtime::ScriptedRuntime;
use polvo::storage::Storage;
use polvo::turns::Turns;
use polvo::types::{AttemptState, NodeId, NodeState, PlanRunSnapshot, PlanState};
use serde_json::json;
use support::{Fixture, node, plan, wait_until};

impl Fixture {
    fn node_state<'a>(&self, snapshot: &'a PlanRunSnapshot, node_id: &NodeId) -> &'a str {
        snapshot
            .nodes
            .iter()
            .find(|n| n.node_id == *node_id)
            .unwrap()
            .state
            .as_str()
    }
}

#[tokio::test]
async fn failed_branch_does_not_block_unrelated_sibling() {
    let fx = Fixture::new(250);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(plan(
            &fx,
            "op_sibling",
            vec![
                node("left", "ada", "Left", &[]),
                node("right", "ada", "Right", &[]),
                node("join", "ada", "Join", &["left"]),
            ],
        ))
        .unwrap();
    fx.fail_running_node(&run.plan_run_id, "left");
    wait_until(Duration::from_secs(5), || {
        fx.node_state(&fx.snapshot(&run.plan_run_id), &"right".into()) == "succeeded"
    })
    .await;
    let later = fx.snapshot(&run.plan_run_id);
    assert_eq!(fx.node_state(&later, &"left".into()), "failed");
    assert_eq!(fx.node_state(&later, &"right".into()), "succeeded");
}

#[tokio::test]
async fn dependents_of_failed_node_stay_blocked() {
    let fx = Fixture::new(250);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(plan(
            &fx,
            "op_blocked",
            vec![
                node("left", "ada", "Left", &[]),
                node("right", "ada", "Right", &[]),
                node("join", "ada", "Join", &["left"]),
            ],
        ))
        .unwrap();
    fx.fail_running_node(&run.plan_run_id, "left");
    wait_until(Duration::from_secs(5), || {
        fx.node_state(&fx.snapshot(&run.plan_run_id), &"right".into()) == "succeeded"
    })
    .await;
    let later = fx.snapshot(&run.plan_run_id);
    let join = later
        .nodes
        .iter()
        .find(|n| n.node_id == "join".into())
        .unwrap();
    assert_eq!(join.state, NodeState::Blocked);
    assert!(join.child_thread_id.is_none());
    assert!(join.attempt_id.is_none());
    assert_eq!(later.status, PlanState::Failed);
}

#[tokio::test]
async fn two_graphs_share_worker_cap_fairly() {
    let fx = Fixture::new(350);
    fx.add_agent("ada", "Ada");
    let graph_a = fx
        .dispatch(plan(
            &fx,
            "op_fair_a",
            vec![
                node("a1", "ada", "A1", &[]),
                node("a2", "ada", "A2", &[]),
                node("a3", "ada", "A3", &[]),
                node("a4", "ada", "A4", &[]),
                node("a5", "ada", "A5", &[]),
                node("a6", "ada", "A6", &[]),
            ],
        ))
        .unwrap();
    let running_a = graph_a
        .nodes
        .iter()
        .filter(|n| n.state == NodeState::Running)
        .count();
    assert_eq!(running_a, 5);
    let graph_b = fx
        .dispatch(plan(&fx, "op_fair_b", vec![node("b1", "ada", "B1", &[])]))
        .unwrap();
    assert_eq!(fx.node_state(&graph_b, &"b1".into()), "ready");
    let first_a = graph_a
        .nodes
        .iter()
        .find(|n| n.state == NodeState::Running)
        .unwrap();
    fx.storage
        .finish_attempt(
            first_a.attempt_id.as_ref().unwrap(),
            AttemptState::Succeeded,
            "freed slot",
        )
        .unwrap();
    schedule_ready_work(&fx.turns, &fx.space_id).unwrap();
    let later_a = fx.snapshot(&graph_a.plan_run_id);
    let later_b = fx.snapshot(&graph_b.plan_run_id);
    assert_eq!(fx.node_state(&later_b, &"b1".into()), "running");
    let a6 = later_a
        .nodes
        .iter()
        .find(|n| n.node_id == "a6".into())
        .unwrap();
    assert_eq!(a6.state, NodeState::Ready);
    assert!(a6.child_thread_id.is_none());
}

#[tokio::test]
async fn retry_creates_new_attempt_and_keeps_failed_evidence() {
    let fx = Fixture::new(250);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(plan(
            &fx,
            "op_retry",
            vec![node("solo", "ada", "Solo", &[])],
        ))
        .unwrap();
    let first_attempt = run.nodes[0].attempt_id.clone().unwrap();
    fx.fail_running_node(&run.plan_run_id, "solo");
    let (status, body) = fx
        .http(
            "POST",
            &format!(
                "/api/v1/spaces/{}/plans/{}/nodes/solo/retry",
                fx.space_id, run.plan_run_id
            ),
            Some(json!({ "graph_revision": run.graph_revision })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let retried = fx.snapshot(&run.plan_run_id);
    let second_attempt = retried.nodes[0]
        .attempt_id
        .clone()
        .expect("retried attempt");
    assert_ne!(first_attempt, second_attempt);
    let attempts = fx
        .storage
        .list_attempts(&fx.space_id, &run.plan_run_id)
        .unwrap();
    assert_eq!(attempts.len(), 2);
    assert_eq!(attempts[0].id, first_attempt);
    assert_eq!(attempts[0].state, AttemptState::Failed);
    assert_eq!(attempts[1].id, second_attempt);
}

#[tokio::test]
async fn cancel_stops_descendants_and_prevents_late_launch() {
    let fx = Fixture::new(400);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(plan(
            &fx,
            "op_cancel",
            vec![
                node("root", "ada", "Root", &[]),
                node("child", "ada", "Child", &["root"]),
            ],
        ))
        .unwrap();
    let threads_before = fx.storage.list_threads(&fx.space_id).unwrap().len();
    let (status, body) = fx
        .http(
            "POST",
            &format!(
                "/api/v1/spaces/{}/plans/{}/cancel",
                fx.space_id, run.plan_run_id
            ),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "cancelled");
    tokio::time::sleep(Duration::from_millis(700)).await;
    let later = fx.snapshot(&run.plan_run_id);
    assert_eq!(later.status, PlanState::Cancelled);
    assert_eq!(fx.node_state(&later, &"root".into()), "cancelled");
    assert_eq!(fx.node_state(&later, &"child".into()), "cancelled");
    let child = later
        .nodes
        .iter()
        .find(|n| n.node_id == "child".into())
        .unwrap();
    assert!(child.child_thread_id.is_none());
    assert_eq!(
        fx.storage.list_threads(&fx.space_id).unwrap().len(),
        threads_before
    );
}

#[tokio::test]
async fn restart_does_not_duplicate_claimed_running_attempt() {
    let fx = Fixture::new(8_000);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(plan(
            &fx,
            "op_restart",
            vec![
                node("n1", "ada", "N1", &[]),
                node("n2", "ada", "N2", &[]),
                node("n3", "ada", "N3", &[]),
                node("n4", "ada", "N4", &[]),
                node("n5", "ada", "N5", &[]),
                node("n6", "ada", "N6", &[]),
            ],
        ))
        .unwrap();
    let claimed: Vec<_> = run
        .nodes
        .iter()
        .filter(|n| n.attempt_id.is_some())
        .map(|n| (n.node_id.clone(), n.attempt_id.clone().unwrap()))
        .collect();
    assert_eq!(claimed.len(), 5);
    let ready = run
        .nodes
        .iter()
        .find(|n| n.state == NodeState::Ready)
        .unwrap()
        .node_id
        .clone();

    let restarted = Storage::open(&fx.services.data_dir.join("polvo.sqlite3")).unwrap();
    restarted.mark_interrupted_on_startup().unwrap();
    reconcile_interrupted_plans(&restarted).unwrap();
    let after = restarted
        .get_plan_run(&fx.space_id, &run.plan_run_id)
        .unwrap()
        .unwrap();
    for (node_id, attempt_id) in &claimed {
        let node = after.nodes.iter().find(|n| n.node_id == *node_id).unwrap();
        assert_eq!(node.state, NodeState::Failed);
        assert_eq!(node.attempt_id.as_ref(), Some(attempt_id));
    }
    let attempts = restarted
        .list_attempts(&fx.space_id, &run.plan_run_id)
        .unwrap();
    assert_eq!(attempts.len(), 5);
    assert!(
        attempts
            .iter()
            .all(|a| a.state == AttemptState::Interrupted)
    );

    let turns = Turns::new(
        restarted.clone(),
        Arc::new(ScriptedRuntime::new(20)),
        TURN_HOOKS,
        fx.services.data_dir.clone(),
    );
    schedule_ready_work(&turns, &fx.space_id).unwrap();
    let resumed = restarted
        .get_plan_run(&fx.space_id, &run.plan_run_id)
        .unwrap()
        .unwrap();
    for (node_id, attempt_id) in &claimed {
        let node = resumed
            .nodes
            .iter()
            .find(|n| n.node_id == *node_id)
            .unwrap();
        assert_eq!(node.attempt_id.as_ref(), Some(attempt_id));
        assert_eq!(node.state, NodeState::Failed);
    }
    let ready_node = resumed.nodes.iter().find(|n| n.node_id == ready).unwrap();
    assert!(ready_node.attempt_id.is_some());
    let attempts = restarted
        .list_attempts(&fx.space_id, &run.plan_run_id)
        .unwrap();
    assert_eq!(attempts.len(), 6);
}

#[tokio::test]
async fn duplicate_completion_and_notification_remain_once_only() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(plan(
            &fx,
            "op_once",
            vec![node("solo", "ada", "Finish once", &[])],
        ))
        .unwrap();
    wait_until(Duration::from_secs(5), || {
        fx.snapshot(&run.plan_run_id).nodes[0].state == NodeState::Succeeded
    })
    .await;
    let attempt_id = fx.snapshot(&run.plan_run_id).nodes[0]
        .attempt_id
        .clone()
        .unwrap();
    fx.storage
        .finish_attempt(&attempt_id, AttemptState::Failed, "late duplicate")
        .unwrap();
    let notes = fx
        .storage
        .list_plan_notifications(&fx.space_id, &run.plan_run_id)
        .unwrap();
    assert_eq!(notes.len(), 1);
    fx.storage
        .record_parent_notification(&polvo::types::NewPlanNotification {
            space_id: fx.space_id.clone(),
            plan_run_id: run.plan_run_id.clone(),
            attempt_id: attempt_id.clone(),
            parent_thread_id: Some(fx.thread_id.clone()),
            parent_run_id: None,
            node_id: "solo".into(),
            payload: json!({ "attempt_id": attempt_id }),
        })
        .unwrap();
    let notes = fx
        .storage
        .list_plan_notifications(&fx.space_id, &run.plan_run_id)
        .unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(
        fx.snapshot(&run.plan_run_id).nodes[0].state,
        NodeState::Succeeded
    );
}
