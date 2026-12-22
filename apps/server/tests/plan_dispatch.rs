mod support;

use std::time::{Duration, Instant};

use http::StatusCode;
use polvo::plans::dispatch_plan;
use polvo::plans::parse_plan;
use polvo::runtime::tools::{ScopedToolExtras, execute_scoped_tool_with};
use polvo::spaces::schema::sha256_hex;
use polvo::types::{
    AttemptState, DispatchPlanRequest, MessageRole, NodeState, PlanRunId, PlanRunSnapshot,
    PlanState, ThreadId,
};
use serde_json::json;
use support::{Fixture, node, plan, wait_until};

fn child_threads(snapshot: &PlanRunSnapshot) -> Vec<ThreadId> {
    snapshot
        .nodes
        .iter()
        .filter_map(|n| n.child_thread_id.clone())
        .collect()
}

#[tokio::test]
async fn invalid_graphs_launch_nothing() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    let before = fx.storage.list_threads(&fx.space_id).unwrap().len();

    let cycle = fx.dispatch(plan(
        &fx,
        "op_cycle",
        vec![node("a", "ada", "A", &["b"]), node("b", "ada", "B", &["a"])],
    ));
    assert!(cycle.is_err(), "{cycle:?}");

    let missing = fx.dispatch(plan(
        &fx,
        "op_missing",
        vec![node("solo", "ghost", "Missing", &[])],
    ));
    assert!(missing.is_err(), "{missing:?}");

    let worker = dispatch_plan(
        &fx.turns,
        &fx.space_id,
        &fx.space_dir,
        &"ada".into(),
        &plan(&fx, "op_worker", vec![node("solo", "ada", "Nope", &[])]),
    );
    assert!(worker.is_err(), "{worker:?}");

    assert!(fx.storage.list_plan_runs(&fx.space_id).unwrap().is_empty());
    assert_eq!(fx.storage.list_threads(&fx.space_id).unwrap().len(), before);
}

#[tokio::test]
async fn the_task_of_an_active_step_is_the_start_of_its_message() {
    let fx = Fixture::new(250);
    fx.add_agent("ada", "Ada");
    let nodes = vec![node("menu", "ada", "Fix the menu", &[])];
    fx.dispatch(plan(&fx, "op_task", nodes)).unwrap();

    let active = fx.storage.active_agents(&fx.space_id).unwrap();
    assert!(
        active[0].task.starts_with("Task `menu`: Fix the menu"),
        "{active:?}"
    );
}

#[tokio::test]
async fn valid_plan_returns_handles_immediately_with_one_thread_per_started_node() {
    let fx = Fixture::new(250);
    fx.add_agent("ada", "Ada");
    let started = Instant::now();
    let run = fx
        .dispatch(plan(
            &fx,
            "op_handles",
            vec![node("build", "ada", "Build it", &[])],
        ))
        .unwrap();
    assert!(started.elapsed() < Duration::from_millis(200));
    assert_eq!(run.nodes.len(), 1);
    assert_eq!(run.nodes[0].state, NodeState::Running);
    let thread_id = run.nodes[0].child_thread_id.clone().expect("child thread");
    assert!(run.nodes[0].attempt_id.is_some());
    assert!(run.nodes[0].child_run_id.is_some());
    let snap = fx
        .storage
        .get_thread_snapshot(&fx.space_id, &thread_id)
        .unwrap();
    assert_eq!(snap.thread.id, thread_id);
    assert_ne!(snap.thread.id, fx.thread_id);
}

#[tokio::test]
async fn independent_ready_nodes_can_both_start() {
    let fx = Fixture::new(80);
    fx.add_agent("ada", "Ada");
    fx.add_agent("milo", "Milo");
    let run = fx
        .dispatch(plan(
            &fx,
            "op_parallel",
            vec![
                node("design", "milo", "Design", &[]),
                node("signup", "ada", "Signup", &[]),
            ],
        ))
        .unwrap();
    let running: Vec<_> = run
        .nodes
        .iter()
        .filter(|n| n.state == NodeState::Running)
        .collect();
    assert_eq!(running.len(), 2);
    assert_eq!(child_threads(&run).len(), 2);
}

#[tokio::test]
async fn dependent_node_waits_for_predecessor_success() {
    let fx = Fixture::new(40);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(plan(
            &fx,
            "op_deps",
            vec![
                node("scope", "polvo", "Scope", &[]),
                node("build", "ada", "Build", &["scope"]),
            ],
        ))
        .unwrap();
    let scope = run
        .nodes
        .iter()
        .find(|n| n.node_id == "scope".into())
        .unwrap();
    let build = run
        .nodes
        .iter()
        .find(|n| n.node_id == "build".into())
        .unwrap();
    assert_eq!(scope.state, NodeState::Running);
    assert_eq!(build.state, NodeState::Blocked);
    assert!(build.child_thread_id.is_none());

    wait_until(Duration::from_secs(5), || {
        let snap = fx.snapshot(&run.plan_run_id);
        snap.nodes
            .iter()
            .find(|n| n.node_id == "build".into())
            .map(|n| n.child_thread_id.is_some())
            .unwrap_or(false)
    })
    .await;
    let later = fx.snapshot(&run.plan_run_id);
    let scope = later
        .nodes
        .iter()
        .find(|n| n.node_id == "scope".into())
        .unwrap();
    let build = later
        .nodes
        .iter()
        .find(|n| n.node_id == "build".into())
        .unwrap();
    assert_eq!(scope.state, NodeState::Succeeded);
    assert!(build.child_thread_id.is_some());
}

#[tokio::test]
async fn child_thread_is_an_independent_conversation() {
    let fx = Fixture::new(30);
    fx.add_agent("ada", "Ada");
    let secret = "PARENT_ONLY_HISTORY_TOKEN";
    let hash = polvo::storage::payload_hash(&json!({ "text": secret }));
    let enq = fx
        .storage
        .enqueue_send(
            &fx.space_id,
            "owner",
            &"parent_msg".into(),
            &fx.thread_id,
            secret,
            &hash,
        )
        .unwrap();
    let _ = enq;
    let run = fx
        .dispatch(plan(
            &fx,
            "op_child",
            vec![node("solo", "ada", "Independent task", &[])],
        ))
        .unwrap();
    let child_id = run.nodes[0].child_thread_id.clone().unwrap();
    wait_until(Duration::from_secs(5), || {
        fx.storage
            .get_thread_snapshot(&fx.space_id, &child_id)
            .map(|s| s.messages.iter().any(|m| m.role == MessageRole::Teammate))
            .unwrap_or(false)
    })
    .await;
    let child = fx
        .storage
        .get_thread_snapshot(&fx.space_id, &child_id)
        .unwrap();
    let parent = fx
        .storage
        .get_thread_snapshot(&fx.space_id, &fx.thread_id)
        .unwrap();
    assert!(parent.messages.iter().any(|m| m.text.contains(secret)));
    assert!(!child.messages.iter().any(|m| m.text.contains(secret)));
    // The task comes from the parent's chat, not from the owner.
    let task = child
        .messages
        .iter()
        .find(|m| m.role == MessageRole::Teammate);
    assert_eq!(
        task.and_then(|m| m.from_thread_id.as_ref()),
        Some(&fx.thread_id)
    );
    assert_eq!(task.and_then(|m| m.step_outcome), None);
    assert!(
        child
            .messages
            .iter()
            .any(|m| m.text.contains("Independent task"))
    );
    assert_ne!(child.thread.id, parent.thread.id);
}

#[tokio::test]
async fn two_servers_in_one_process_run_their_own_plans() {
    let slow = Fixture::new(60_000);
    let fast = Fixture::new(0);
    let delegate = |fx: &Fixture| {
        fx.add_agent("ada", "Ada");
        let outcome = execute_scoped_tool_with(
            &fx.space_id,
            &fx.space_dir,
            &"polvo".into(),
            &fx.services.wiki_index,
            "delegate_task",
            &json!({ "agent": "ada", "task": "Work" }),
            ScopedToolExtras {
                storage: Some(&fx.storage),
                thread_id: Some(&fx.thread_id),
                run_id: None,
                plans: Some(&fx.turns.plan_caller()),
            },
        );
        assert!(!outcome.is_error, "{:?}", outcome.output);
        PlanRunId::from(outcome.output["plan_run_id"].as_str().unwrap())
    };
    let slow_plan = delegate(&slow);
    let fast_plan = delegate(&fast);
    wait_until(Duration::from_secs(5), || {
        fast.snapshot(&fast_plan).status == PlanState::Succeeded
    })
    .await;
    assert_eq!(slow.snapshot(&slow_plan).nodes[0].state, NodeState::Running);
}

#[tokio::test]
async fn worker_cannot_submit_plan() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    let outcome = execute_scoped_tool_with(
        &fx.space_id,
        &fx.space_dir,
        &"ada".into(),
        &fx.services.wiki_index,
        "submit_plan",
        &json!({
            "operation_id": "op_worker_tool",
            "nodes": [{
                "id": "solo",
                "phase": "build",
                "agent": "ada",
                "title": "Nope",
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
    assert!(fx.storage.list_plan_runs(&fx.space_id).unwrap().is_empty());
}

#[tokio::test]
async fn editing_plan_file_after_dispatch_does_not_change_pinned_revision() {
    let fx = Fixture::new(40);
    fx.add_agent("ada", "Ada");
    std::fs::create_dir_all(fx.space_dir.join("plans")).unwrap();
    let original = r#"# Pin test

## Executive summary
Keep the dispatched revision.

## Execution flow
```polvo:flow
version: 1
steps:
  - { id: solo, phase: build, agent: ada, title: Original task, depends_on: [] }
```
"#;
    let plan_path = fx.space_dir.join("plans/pin.plan");
    std::fs::write(&plan_path, original).unwrap();
    let opened = std::fs::read_to_string(&plan_path).unwrap();
    assert_eq!(opened, original);
    assert!(parse_plan(&opened).ok());
    assert!(fx.storage.list_plan_runs(&fx.space_id).unwrap().is_empty());

    let run = fx
        .dispatch(DispatchPlanRequest {
            operation_id: "op_pin".to_string(),
            parent_thread_id: Some(fx.thread_id.clone()),
            parent_run_id: None,
            dispatcher_agent_id: None,
            source_path: Some("plans/pin.plan".to_string()),
            source: None,
            nodes: None,
            goal: None,
            title: None,
        })
        .unwrap();
    let pinned = run.source_revision.clone();
    assert_eq!(pinned, sha256_hex(original.as_bytes()));
    assert_eq!(run.source_path.as_deref(), Some("plans/pin.plan"));

    let edited = original.replace("Original task", "Edited after dispatch");
    std::fs::write(&plan_path, &edited).unwrap();
    let later = fx.snapshot(&run.plan_run_id);
    assert_eq!(later.source_revision, pinned);
    assert_eq!(later.nodes[0].title, "Original task");
    assert_eq!(later.nodes[0].attempt_id, run.nodes[0].attempt_id);
    assert_eq!(later.nodes[0].child_thread_id, run.nodes[0].child_thread_id);
}

#[tokio::test]
async fn child_completion_records_one_durable_parent_notification() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(plan(
            &fx,
            "op_notify",
            vec![node("solo", "ada", "Finish me", &[])],
        ))
        .unwrap();
    wait_until(Duration::from_secs(5), || {
        fx.snapshot(&run.plan_run_id).nodes[0].state == NodeState::Succeeded
    })
    .await;
    let notes = fx
        .storage
        .list_plan_notifications(&fx.space_id, &run.plan_run_id)
        .unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].node_id, "solo".into());
}

#[tokio::test]
async fn duplicate_dispatch_with_same_operation_id_does_not_duplicate_threads() {
    let fx = Fixture::new(40);
    fx.add_agent("ada", "Ada");
    let first = fx
        .dispatch(plan(&fx, "op_idem", vec![node("solo", "ada", "Once", &[])]))
        .unwrap();
    let threads_after_first = fx.storage.list_threads(&fx.space_id).unwrap().len();
    let second = fx
        .dispatch(plan(&fx, "op_idem", vec![node("solo", "ada", "Once", &[])]))
        .unwrap();
    assert_eq!(first.plan_run_id, second.plan_run_id);
    assert_eq!(
        first.nodes[0].child_thread_id,
        second.nodes[0].child_thread_id
    );
    assert_eq!(
        fx.storage.list_threads(&fx.space_id).unwrap().len(),
        threads_after_first
    );
}

#[tokio::test]
async fn http_dispatch_and_get_return_run_snapshot() {
    let fx = Fixture::new(30);
    fx.add_agent("ada", "Ada");
    let (status, body) = fx
        .http(
            "POST",
            &format!("/api/v1/spaces/{}/plans/dispatch", fx.space_id),
            Some(json!({
                "operation_id": "op_http",
                "parent_thread_id": fx.thread_id,
                "nodes": [{
                    "id": "solo",
                    "phase": "build",
                    "agent": "ada",
                    "title": "HTTP task",
                    "depends_on": []
                }]
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let plan_run_id = body["plan_run_id"].as_str().unwrap();
    let (status, snap) = fx
        .http(
            "GET",
            &format!("/api/v1/spaces/{}/plans/{plan_run_id}", fx.space_id),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{snap}");
    assert_eq!(snap["plan_run_id"], plan_run_id);
    assert!(snap["source_revision"].as_str().unwrap().len() >= 32);
    assert!(snap["nodes"][0]["child_thread_id"].as_str().is_some());
}

#[tokio::test]
async fn dispatch_reads_plan_from_bound_project_path() {
    let fx = Fixture::new(30);
    fx.add_agent("ada", "Ada");
    let project = fx.tmp.path().join("atlas");
    std::fs::create_dir_all(project.join("plans")).unwrap();
    let source = r#"# Project pin

## Executive summary
Dispatch from the attached project.

## Execution flow
```polvo:flow
version: 1
steps:
  - { id: solo, phase: build, agent: ada, title: Project task, depends_on: [] }
```
"#;
    std::fs::write(project.join("plans/launch.plan"), source).unwrap();
    fx.storage
        .upsert_project_binding(
            &fx.space_id,
            "atlas",
            "Atlas",
            &project.canonicalize().unwrap().to_string_lossy(),
            "ordinary_folder",
        )
        .unwrap();

    let run = fx
        .dispatch(DispatchPlanRequest {
            operation_id: "op_project_path".to_string(),
            parent_thread_id: Some(fx.thread_id.clone()),
            parent_run_id: None,
            dispatcher_agent_id: None,
            source_path: Some("projects/Atlas/plans/launch.plan".to_string()),
            source: None,
            nodes: None,
            goal: None,
            title: None,
        })
        .unwrap();
    assert_eq!(
        run.source_path.as_deref(),
        Some("projects/Atlas/plans/launch.plan")
    );
    assert_eq!(run.source_revision, sha256_hex(source.as_bytes()));
    assert_eq!(run.nodes[0].title, "Project task");
}

#[tokio::test]
async fn http_list_plan_runs_filters_by_source_path() {
    let fx = Fixture::new(30);
    fx.add_agent("ada", "Ada");
    std::fs::write(
        fx.space_dir.join("wiki/launch.plan"),
        "# Wiki pin\n\n## Execution flow\n```polvo:flow\nversion: 1\nsteps:\n  - { id: solo, phase: build, agent: ada, title: Wiki task, depends_on: [] }\n```\n",
    )
    .unwrap();
    let (status, dispatched) = fx
        .http(
            "POST",
            &format!("/api/v1/spaces/{}/plans/dispatch", fx.space_id),
            Some(json!({
                "operation_id": "op_list",
                "parent_thread_id": fx.thread_id,
                "source_path": "wiki/launch.plan"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{dispatched}");
    let plan_run_id = dispatched["plan_run_id"].as_str().unwrap();

    let (status, listed) = fx
        .http(
            "GET",
            &format!(
                "/api/v1/spaces/{}/plans?source_path=wiki/launch.plan",
                fx.space_id
            ),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed["runs"].as_array().unwrap().len(), 1);
    assert_eq!(listed["runs"][0]["plan_run_id"], plan_run_id);
    assert_eq!(listed["runs"][0]["source_path"], "wiki/launch.plan");

    let (status, other) = fx
        .http(
            "GET",
            &format!(
                "/api/v1/spaces/{}/plans?source_path=wiki/missing.plan",
                fx.space_id
            ),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{other}");
    assert_eq!(other["runs"].as_array().unwrap().len(), 0);

    let (status, by_thread) = fx
        .http(
            "GET",
            &format!(
                "/api/v1/spaces/{}/plans?parent_thread_id={}",
                fx.space_id, fx.thread_id
            ),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{by_thread}");
    assert_eq!(by_thread["runs"][0]["plan_run_id"], plan_run_id);
}

#[test]
fn list_spaces_returns_portable_agent_ids_on_threads() {
    let fx = Fixture::new(20);
    let listed = fx.storage.list_spaces().unwrap();
    let space = listed.iter().find(|s| s.id == fx.space_id).unwrap();
    assert!(
        space
            .threads
            .iter()
            .all(|thread| thread.agent_id == "polvo".into())
    );
    assert!(space.agents.iter().all(|agent| agent.id == "polvo".into()));
}

#[tokio::test]
async fn open_pages_hear_about_every_change_of_a_plan() {
    let fx = Fixture::new(40);
    fx.add_agent("ada", "Ada");
    let mut events = fx.storage.hub.subscribe(&fx.space_id);
    let mut changes = || {
        std::iter::from_fn(|| events.try_recv().ok())
            .filter(|event| event.kind == "plans.changed")
            .count()
    };

    let run = fx
        .dispatch(plan(
            &fx,
            "op_changes",
            vec![node("solo", "ada", "Tell the page", &[])],
        ))
        .unwrap();
    assert!(changes() > 0, "a new plan");

    // A page that loads the plans after each event ends with the final state.
    let mut shown = fx.snapshot(&run.plan_run_id);
    wait_until(Duration::from_secs(5), || {
        if changes() > 0 {
            shown = fx.snapshot(&run.plan_run_id);
        }
        shown.nodes[0].state == NodeState::Succeeded
    })
    .await;

    // Looking for work changes nothing, so it must not make pages load again.
    tokio::time::sleep(Duration::from_millis(100)).await;
    changes();
    fx.storage.claim_ready_nodes(&fx.space_id, 4).unwrap();
    assert_eq!(changes(), 0);
}

/// A teammate whose turns fail before they say anything, as one without a model account does.
struct FailingRuntime;

#[async_trait::async_trait]
impl polvo::runtime::Runtime for FailingRuntime {
    async fn run_turn(
        &self,
        _req: polvo::runtime::TurnRequest,
        sink: tokio::sync::mpsc::Sender<polvo::runtime::RuntimeEvent>,
    ) {
        let _ = sink.send(polvo::runtime::RuntimeEvent::RunStarted).await;
        let _ = sink
            .send(polvo::runtime::RuntimeEvent::RunFinished {
                outcome: polvo::types::RunOutcome::Failed,
                error: Some(polvo::types::RunError {
                    code: "no_account".to_string(),
                    message: "No account can run this model".to_string(),
                }),
            })
            .await;
    }

    async fn cancel(&self, _run_id: &polvo::types::RunId) {}
}

#[tokio::test]
async fn a_long_task_is_delegated_and_a_failed_step_says_why() {
    let fx = Fixture::with_runtime(std::sync::Arc::new(FailingRuntime));
    fx.add_agent("vero", "Vero");
    let task = format!(
        "Review the branch.\n{}The end.",
        "Check every screen. ".repeat(30)
    );
    let outcome = execute_scoped_tool_with(
        &fx.space_id,
        &fx.space_dir,
        &"polvo".into(),
        &fx.services.wiki_index,
        "delegate_task",
        &json!({ "agent": "vero", "task": task, "artifact": "wiki/reviews/x.md" }),
        ScopedToolExtras {
            storage: Some(&fx.storage),
            thread_id: Some(&fx.thread_id),
            run_id: None,
            plans: Some(&fx.turns.plan_caller()),
        },
    );
    assert!(!outcome.is_error, "{:?}", outcome.output);
    assert_eq!(outcome.output["nodes"][0]["title"], "Review the branch.");
    let plan_run_id = PlanRunId::from(outcome.output["plan_run_id"].as_str().unwrap());

    wait_until(Duration::from_secs(5), || {
        fx.snapshot(&plan_run_id).status == PlanState::Failed
    })
    .await;
    let child = child_threads(&fx.snapshot(&plan_run_id)).remove(0);
    let prompt = fx
        .storage
        .get_thread_snapshot(&fx.space_id, &child)
        .unwrap();
    let texts: Vec<&str> = prompt.messages.iter().map(|m| m.text.as_str()).collect();
    assert!(texts.iter().any(|t| t.contains("The end.")), "{texts:?}");
    let notes = fx
        .storage
        .list_plan_notifications(&fx.space_id, &plan_run_id)
        .unwrap();
    assert_eq!(
        notes[0].payload["summary"],
        "Error (no_account): No account can run this model"
    );
    // The parent's chat shows the result as a failed step, without the plan's run.
    let result = || {
        fx.storage
            .get_thread_snapshot(&fx.space_id, &fx.thread_id)
            .unwrap()
            .messages
            .into_iter()
            .find(|m| m.role == MessageRole::Teammate)
    };
    wait_until(Duration::from_secs(5), || result().is_some()).await;
    assert_eq!(result().unwrap().step_outcome, Some(AttemptState::Failed));
}

#[tokio::test]
async fn a_refused_plan_says_what_is_wrong() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    let err = fx
        .dispatch(plan(
            &fx,
            "op_long_title",
            vec![node("solo", "ada", &"t".repeat(300), &[])],
        ))
        .unwrap_err()
        .to_string();
    assert!(err.contains("title exceeds 200 bytes"), "{err}");
    assert!(err.contains("oversized_input"), "{err}");
}
