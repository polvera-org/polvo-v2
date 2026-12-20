mod support;

use std::time::Duration;

use http::StatusCode;
use polvo::plans::revise_plan;
use polvo::runtime::tools::{ScopedToolExtras, execute_scoped_tool_with};
use polvo::types::{
    InlinePlanNode, NodeId, NodeState, PlanRunId, PlanRunSnapshot, PlanState, RevisePlanRequest,
};
use serde_json::json;
use support::{Fixture, node, plan, wait_until};

impl Fixture {
    fn revise(
        &self,
        plan_run_id: &PlanRunId,
        req: RevisePlanRequest,
    ) -> anyhow::Result<PlanRunSnapshot> {
        revise_plan(
            &self.turns,
            &self.space_id,
            &self.space_dir,
            &"polvo".into(),
            plan_run_id,
            &req,
        )
    }

    fn node<'a>(
        &self,
        snapshot: &'a PlanRunSnapshot,
        node_id: &str,
    ) -> &'a polvo::types::PlanNodeSnapshot {
        snapshot
            .nodes
            .iter()
            .find(|n| n.node_id.as_str() == node_id)
            .unwrap()
    }
}

fn revise_req(
    operation_id: &str,
    graph_revision: u32,
    reason: &str,
    nodes: Vec<InlinePlanNode>,
) -> RevisePlanRequest {
    RevisePlanRequest {
        operation_id: operation_id.to_string(),
        graph_revision,
        reason: reason.to_string(),
        nodes,
        cancelled_nodes: Vec::new(),
    }
}

#[tokio::test]
async fn add_recovery_node_after_failed_test_keeps_succeeded_sibling() {
    let fx = Fixture::new(250);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(plan(
            &fx,
            "op_recover",
            vec![
                node("build", "ada", "Build", &[]),
                node("docs", "ada", "Docs", &[]),
                node("test", "ada", "Test", &["build"]),
            ],
        ))
        .unwrap();
    wait_until(Duration::from_secs(5), || {
        fx.node(&fx.snapshot(&run.plan_run_id), "docs").state == NodeState::Succeeded
    })
    .await;
    wait_until(Duration::from_secs(5), || {
        fx.node(&fx.snapshot(&run.plan_run_id), "test").state == NodeState::Running
    })
    .await;
    fx.fail_running_node(&run.plan_run_id, "test");
    let before = fx.snapshot(&run.plan_run_id);
    let docs_attempt = fx.node(&before, "docs").attempt_id.clone();
    let revised = fx
        .revise(
            &run.plan_run_id,
            revise_req(
                "rev_recover",
                before.graph_revision,
                "Add diagnosis after the failed test",
                vec![
                    node("build", "ada", "Build", &[]),
                    node("docs", "ada", "Docs", &[]),
                    node("test", "ada", "Test", &["build"]),
                    node("diagnose", "ada", "Diagnose failure", &["build"]),
                    node("retest", "ada", "Retest", &["diagnose"]),
                ],
            ),
        )
        .unwrap();
    assert_eq!(revised.graph_revision, before.graph_revision + 1);
    assert_eq!(fx.node(&revised, "docs").state, NodeState::Succeeded);
    assert_eq!(fx.node(&revised, "docs").attempt_id, docs_attempt);
    assert_eq!(fx.node(&revised, "test").state, NodeState::Failed);
    assert!(revised.nodes.iter().any(|n| n.node_id == "diagnose".into()));
    wait_until(Duration::from_secs(5), || {
        fx.node(&fx.snapshot(&run.plan_run_id), "retest").state == NodeState::Succeeded
    })
    .await;
    let later = fx.snapshot(&run.plan_run_id);
    assert_eq!(fx.node(&later, "docs").attempt_id, docs_attempt);
    let attempts = fx
        .storage
        .list_attempts(&fx.space_id, &run.plan_run_id)
        .unwrap();
    assert_eq!(
        attempts
            .iter()
            .filter(|a| a.node_id == "docs".into())
            .count(),
        1
    );
}

#[tokio::test]
async fn replace_pending_worker() {
    let fx = Fixture::new(400);
    fx.add_agent("ada", "Ada");
    fx.add_agent("milo", "Milo");
    let run = fx
        .dispatch(plan(
            &fx,
            "op_replace",
            vec![
                node("root", "ada", "Root", &[]),
                node("pending", "ada", "Pending work", &["root"]),
            ],
        ))
        .unwrap();
    assert_eq!(fx.node(&run, "pending").state, NodeState::Blocked);
    let revised = fx
        .revise(
            &run.plan_run_id,
            revise_req(
                "rev_replace",
                run.graph_revision,
                "Replace the pending worker",
                vec![
                    node("root", "ada", "Root", &[]),
                    node("pending", "milo", "Pending work", &["root"]),
                ],
            ),
        )
        .unwrap();
    assert_eq!(fx.node(&revised, "pending").agent_id, "milo".into());
    assert_eq!(fx.node(&revised, "root").state, NodeState::Running);
    assert_eq!(
        fx.node(&revised, "root").attempt_id,
        fx.node(&run, "root").attempt_id
    );
}

#[tokio::test]
async fn change_pending_dependencies() {
    let fx = Fixture::new(400);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(plan(
            &fx,
            "op_deps",
            vec![
                node("root", "ada", "Root", &[]),
                node("left", "ada", "Left", &["root"]),
                node("right", "ada", "Right", &["root"]),
            ],
        ))
        .unwrap();
    let revised = fx
        .revise(
            &run.plan_run_id,
            revise_req(
                "rev_deps",
                run.graph_revision,
                "Make right wait for left",
                vec![
                    node("root", "ada", "Root", &[]),
                    node("left", "ada", "Left", &["root"]),
                    node("right", "ada", "Right", &["left"]),
                ],
            ),
        )
        .unwrap();
    assert_eq!(fx.node(&revised, "right").depends_on, vec!["left".into()]);
    assert_eq!(fx.node(&revised, "right").state, NodeState::Blocked);
    assert_eq!(fx.node(&revised, "root").state, NodeState::Running);
}

#[tokio::test]
async fn stale_graph_revision_is_rejected_and_running_work_unchanged() {
    let fx = Fixture::new(500);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(plan(
            &fx,
            "op_stale",
            vec![node("solo", "ada", "Solo", &[])],
        ))
        .unwrap();
    let attempt = fx.node(&run, "solo").attempt_id.clone();
    let err = fx
        .revise(
            &run.plan_run_id,
            revise_req(
                "rev_stale",
                run.graph_revision + 9,
                "Stale edit",
                vec![node("solo", "ada", "Solo", &[])],
            ),
        )
        .unwrap_err();
    assert!(err.to_string().contains("stale graph revision"));
    let later = fx.snapshot(&run.plan_run_id);
    assert_eq!(later.graph_revision, run.graph_revision);
    assert_eq!(fx.node(&later, "solo").state, NodeState::Running);
    assert_eq!(fx.node(&later, "solo").attempt_id, attempt);

    let (status, body) = fx
        .http(
            "POST",
            &format!(
                "/api/v1/spaces/{}/plans/{}/revise",
                fx.space_id, run.plan_run_id
            ),
            Some(json!({
                "operation_id": "rev_stale_http",
                "graph_revision": 99,
                "reason": "Stale HTTP edit",
                "nodes": [{
                    "id": "solo",
                    "phase": "build",
                    "agent": "ada",
                    "title": "Solo",
                    "depends_on": []
                }]
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "stale_graph_revision");
}

#[tokio::test]
async fn cyclic_update_is_rejected_and_previous_graph_intact() {
    let fx = Fixture::new(400);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(plan(
            &fx,
            "op_cycle",
            vec![
                node("root", "ada", "Root", &[]),
                node("child", "ada", "Child", &["root"]),
            ],
        ))
        .unwrap();
    let err = fx
        .revise(
            &run.plan_run_id,
            revise_req(
                "rev_cycle",
                run.graph_revision,
                "Introduce a cycle",
                vec![
                    node("root", "ada", "Root", &["child"]),
                    node("child", "ada", "Child", &["root"]),
                ],
            ),
        )
        .unwrap_err();
    assert!(err.to_string().contains("cycle") || err.to_string().contains("invalid plan graph"));
    let later = fx.snapshot(&run.plan_run_id);
    assert_eq!(later.graph_revision, run.graph_revision);
    assert_eq!(fx.node(&later, "root").depends_on, Vec::<NodeId>::new());
    assert_eq!(fx.node(&later, "child").depends_on, vec!["root".into()]);
    assert_eq!(fx.node(&later, "root").state, NodeState::Running);
}

#[tokio::test]
async fn duplicate_operation_id_is_idempotent() {
    let fx = Fixture::new(400);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(plan(
            &fx,
            "op_dup_base",
            vec![
                node("root", "ada", "Root", &[]),
                node("pending", "ada", "Pending", &["root"]),
            ],
        ))
        .unwrap();
    let req = revise_req(
        "rev_dup",
        run.graph_revision,
        "Add a recovery note",
        vec![
            node("root", "ada", "Root", &[]),
            node("pending", "ada", "Pending", &["root"]),
            node("extra", "ada", "Extra", &["root"]),
        ],
    );
    let first = fx.revise(&run.plan_run_id, req.clone()).unwrap();
    let second = fx.revise(&run.plan_run_id, req).unwrap();
    assert_eq!(first.graph_revision, run.graph_revision + 1);
    assert_eq!(second.graph_revision, first.graph_revision);
    assert_eq!(second.nodes.len(), first.nodes.len());
}

#[tokio::test]
async fn cannot_rewrite_succeeded_node() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    fx.add_agent("milo", "Milo");
    let run = fx
        .dispatch(plan(
            &fx,
            "op_succeeded",
            vec![node("solo", "ada", "Solo", &[])],
        ))
        .unwrap();
    wait_until(Duration::from_secs(5), || {
        fx.node(&fx.snapshot(&run.plan_run_id), "solo").state == NodeState::Succeeded
    })
    .await;
    let before = fx.snapshot(&run.plan_run_id);
    let err = fx
        .revise(
            &run.plan_run_id,
            revise_req(
                "rev_rewrite",
                before.graph_revision,
                "Rewrite completed work",
                vec![node("solo", "milo", "Solo", &[])],
            ),
        )
        .unwrap_err();
    assert!(err.to_string().contains("succeeded node"));
    let later = fx.snapshot(&run.plan_run_id);
    assert_eq!(later.graph_revision, before.graph_revision);
    assert_eq!(fx.node(&later, "solo").agent_id, "ada".into());
    assert_eq!(
        fx.node(&later, "solo").attempt_id,
        fx.node(&before, "solo").attempt_id
    );
}

#[tokio::test]
async fn http_revise_and_get_snapshot() {
    let fx = Fixture::new(400);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(plan(
            &fx,
            "op_http",
            vec![
                node("root", "ada", "Root", &[]),
                node("pending", "ada", "Pending", &["root"]),
            ],
        ))
        .unwrap();
    let (status, body) = fx
        .http(
            "POST",
            &format!(
                "/api/v1/spaces/{}/plans/{}/revise",
                fx.space_id, run.plan_run_id
            ),
            Some(json!({
                "operation_id": "rev_http",
                "graph_revision": run.graph_revision,
                "reason": "Add a follow-up task",
                "nodes": [
                    {"id": "root", "phase": "build", "agent": "ada", "title": "Root", "depends_on": []},
                    {"id": "pending", "phase": "build", "agent": "ada", "title": "Pending", "depends_on": ["root"]},
                    {"id": "follow", "phase": "review", "agent": "ada", "title": "Follow", "depends_on": ["pending"]}
                ]
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["graph_revision"], run.graph_revision + 1);
    let (get_status, snap) = fx
        .http(
            "GET",
            &format!("/api/v1/spaces/{}/plans/{}", fx.space_id, run.plan_run_id),
            None,
        )
        .await;
    assert_eq!(get_status, StatusCode::OK, "{snap}");
    assert_eq!(snap["graph_revision"], run.graph_revision + 1);
    let ids: Vec<&str> = snap["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["node_id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&"follow"));
}

#[tokio::test]
async fn worker_cannot_revise() {
    let fx = Fixture::new(400);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(plan(
            &fx,
            "op_worker",
            vec![node("solo", "ada", "Solo", &[])],
        ))
        .unwrap();
    let outcome = execute_scoped_tool_with(
        &fx.space_id,
        &fx.space_dir,
        &"ada".into(),
        &fx.services.wiki_index,
        "revise_plan",
        &json!({
            "plan_run_id": run.plan_run_id,
            "operation_id": "rev_worker",
            "graph_revision": run.graph_revision,
            "reason": "Worker rewrite",
            "nodes": [{
                "id": "solo",
                "phase": "build",
                "agent": "ada",
                "title": "Solo",
                "depends_on": []
            }]
        }),
        ScopedToolExtras {
            storage: Some(&fx.storage),
            thread_id: Some(&fx.thread_id),
            run_id: None,
            plans: Some(&fx.turns.plan_caller()),
        },
    );
    assert!(outcome.is_error);
    assert_eq!(outcome.output["error"], "main_agent_required");
    assert_eq!(
        fx.snapshot(&run.plan_run_id).graph_revision,
        run.graph_revision
    );
}

#[tokio::test]
async fn same_operation_id_on_another_run_does_not_replay_the_first() {
    let fx = Fixture::new(400);
    fx.add_agent("ada", "Ada");
    let first = fx
        .dispatch(plan(
            &fx,
            "op_scope_a",
            vec![
                node("root", "ada", "Root", &[]),
                node("pending", "ada", "Pending", &["root"]),
            ],
        ))
        .unwrap();
    let second = fx
        .dispatch(plan(
            &fx,
            "op_scope_b",
            vec![
                node("root", "ada", "Root", &[]),
                node("pending", "ada", "Pending", &["root"]),
            ],
        ))
        .unwrap();
    let shared = "rev_shared";
    fx.revise(
        &first.plan_run_id,
        revise_req(
            shared,
            first.graph_revision,
            "Add follow-up on the first run",
            vec![
                node("root", "ada", "Root", &[]),
                node("pending", "ada", "Pending", &["root"]),
                node("follow_a", "ada", "Follow A", &["pending"]),
            ],
        ),
    )
    .unwrap();
    let revised_second = fx
        .revise(
            &second.plan_run_id,
            revise_req(
                shared,
                second.graph_revision,
                "Add follow-up on the second run",
                vec![
                    node("root", "ada", "Root", &[]),
                    node("pending", "ada", "Pending", &["root"]),
                    node("follow_b", "ada", "Follow B", &["pending"]),
                ],
            ),
        )
        .unwrap();
    assert_eq!(revised_second.plan_run_id, second.plan_run_id);
    assert!(
        revised_second
            .nodes
            .iter()
            .any(|n| n.node_id == "follow_b".into())
    );
    assert!(
        !revised_second
            .nodes
            .iter()
            .any(|n| n.node_id == "follow_a".into())
    );
}

#[tokio::test]
async fn cancelled_running_node_can_be_replaced() {
    let fx = Fixture::new(500);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(plan(
            &fx,
            "op_cancel_replace",
            vec![
                node("root", "ada", "Root", &[]),
                node("child", "ada", "Child", &["root"]),
            ],
        ))
        .unwrap();
    assert_eq!(fx.node(&run, "root").state, NodeState::Running);
    let mut req = revise_req(
        "rev_cancel_replace",
        run.graph_revision,
        "Replace the running root after cancel",
        vec![
            node("root", "ada", "Root", &[]),
            node("root2", "ada", "Root replacement", &[]),
            node("child", "ada", "Child", &["root2"]),
        ],
    );
    req.cancelled_nodes = vec!["root".into()];
    let revised = fx.revise(&run.plan_run_id, req).unwrap();
    assert_eq!(fx.node(&revised, "root").state, NodeState::Cancelled);
    assert_eq!(fx.node(&revised, "child").depends_on, vec!["root2".into()]);
    wait_until(Duration::from_secs(8), || {
        fx.node(&fx.snapshot(&run.plan_run_id), "child").state == NodeState::Succeeded
    })
    .await;
    let later = fx.snapshot(&run.plan_run_id);
    assert_eq!(later.status, PlanState::Succeeded);
    assert_eq!(fx.node(&later, "root").state, NodeState::Cancelled);
}

#[tokio::test]
async fn revise_records_plan_updated_event() {
    let fx = Fixture::new(400);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(plan(
            &fx,
            "op_event",
            vec![
                node("root", "ada", "Root", &[]),
                node("pending", "ada", "Pending", &["root"]),
            ],
        ))
        .unwrap();
    fx.revise(
        &run.plan_run_id,
        revise_req(
            "rev_event",
            run.graph_revision,
            "Need a review step",
            vec![
                node("root", "ada", "Root", &[]),
                node("pending", "ada", "Pending", &["root"]),
                node("review", "ada", "Review", &["pending"]),
            ],
        ),
    )
    .unwrap();
    let replay = fx.storage.get_events_after(&fx.space_id, 0).unwrap();
    let events = match replay {
        polvo::storage::EventsReplay::Events(evts) => evts,
        other => panic!("unexpected replay {other:?}"),
    };
    let updated = events
        .iter()
        .find(|event| event.kind == "plan.updated")
        .expect("plan.updated event");
    assert_eq!(updated.data["reason"], "Need a review step");
    assert_eq!(updated.data["message"], "Plan updated");
    assert_eq!(updated.thread_id, fx.thread_id);
    let snapshot = fx.snapshot(&run.plan_run_id);
    assert_eq!(snapshot.revisions.len(), 1);
    assert_eq!(snapshot.revisions[0].reason, "Need a review step");
    assert_eq!(snapshot.revisions[0].graph_revision, 2);
}
