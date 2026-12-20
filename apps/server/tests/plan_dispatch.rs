use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use http::{Request, StatusCode, header};
use polvo::auth::AuthService;
use polvo::events::EventHub;
use polvo::http::{AppState, build_router};
use polvo::plans::parse_plan;
use polvo::plans::{TURN_HOOKS, dispatch_plan};
use polvo::runtime::ScriptedRuntime;
use polvo::runtime::tools::{ScopedToolExtras, execute_scoped_tool_with};
use polvo::spaces::create_agent::create_specialist_agent;
use polvo::spaces::schema::{bootstrap_space, load_and_validate_space, sha256_hex};
use polvo::storage::Storage;
use polvo::turns::Turns;
use polvo::types::{CreateAgentRequest, DispatchPlanRequest, InlinePlanNode, PlanRunSnapshot};
use polvo::wiki::WikiIndexManager;
use serde_json::json;
use tempfile::TempDir;
use tower::ServiceExt;

struct Fixture {
    _tmp: TempDir,
    space_dir: PathBuf,
    storage: Storage,
    space_id: String,
    parent_thread_id: String,
    turns: Turns,
    wiki: WikiIndexManager,
    app: axum::Router,
    bearer: String,
}

impl Fixture {
    fn new(delay_ms: u64) -> Self {
        let tmp = TempDir::new().unwrap();
        let space_dir = tmp.path().join("space");
        bootstrap_space(&space_dir, "Plan Dispatch").unwrap();
        let loaded = load_and_validate_space(&space_dir, "pending").unwrap();
        let data_dir = tmp.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let storage = Storage::open(&data_dir.join("polvo.sqlite3")).unwrap();
        let (rec, _) = storage
            .register_or_open_space(
                &space_dir.to_string_lossy(),
                &loaded.space_yaml.id,
                &loaded.space_yaml.title,
                &loaded.space_yaml.main_agent,
                &loaded.space_yaml.default_model,
            )
            .unwrap();
        let parent = storage
            .create_thread(&rec.id, "polvo", "Parent conversation")
            .unwrap();
        let hub = EventHub::new();
        let runtime = Arc::new(ScriptedRuntime::new(delay_ms));
        let turns = Turns::new(storage.clone(), hub.clone(), runtime, TURN_HOOKS);
        let (auth, _) = AuthService::initialize(&data_dir, 4141, false).unwrap();
        let bearer = std::fs::read_to_string(data_dir.join("install.key"))
            .unwrap()
            .trim()
            .to_string();
        let wiki = WikiIndexManager::new(data_dir.join("wiki-idx"));
        let secrets = polvo::broker::SecretStore::open_or_create(&data_dir).unwrap();
        let state = AppState {
            storage: storage.clone(),
            auth,
            hub: hub.clone(),
            turns: turns.clone(),
            wiki_index: wiki.clone(),
            secrets,
            oauth: polvo::oauth::OAuthHub::new(data_dir.clone()),
            broker: None,
            data_dir_writable: true,
            runtime_mode: "scripted".to_string(),
            web_dist_dir: tmp.path().join("dist"),
        };
        Self {
            _tmp: tmp,
            space_dir,
            storage,
            space_id: rec.id,
            parent_thread_id: parent.id,
            turns,
            wiki,
            app: build_router(state),
            bearer,
        }
    }

    fn add_agent(&self, id: &str, name: &str) {
        create_specialist_agent(
            &self.space_dir,
            &self.space_id,
            "polvo",
            &CreateAgentRequest {
                id: Some(id.to_string()),
                name: name.to_string(),
                purpose: Some(name.to_string()),
                ..Default::default()
            },
            Some(&self.storage),
        )
        .unwrap();
    }

    fn dispatch(&self, req: DispatchPlanRequest) -> anyhow::Result<PlanRunSnapshot> {
        dispatch_plan(&self.turns, &self.space_id, &self.space_dir, "polvo", &req)
    }

    fn snapshot(&self, plan_run_id: &str) -> PlanRunSnapshot {
        self.storage
            .get_plan_run(&self.space_id, plan_run_id)
            .unwrap()
            .unwrap()
    }

    async fn http(
        &self,
        method: &str,
        uri: &str,
        body: Option<serde_json::Value>,
    ) -> (StatusCode, serde_json::Value) {
        let mut builder = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::HOST, "127.0.0.1:4141")
            .header(header::ORIGIN, "http://127.0.0.1:4141")
            .header(header::AUTHORIZATION, format!("Bearer {}", self.bearer));
        let req_body = if let Some(b) = body {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(serde_json::to_vec(&b).unwrap())
        } else {
            Body::empty()
        };
        let resp = self
            .app
            .clone()
            .oneshot(builder.body(req_body).unwrap())
            .await
            .unwrap();
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), 2 * 1024 * 1024)
            .await
            .unwrap();
        let value = serde_json::from_slice(&bytes).unwrap_or(json!({}));
        (status, value)
    }
}

fn node(id: &str, agent: &str, title: &str, depends_on: &[&str]) -> InlinePlanNode {
    InlinePlanNode {
        id: id.to_string(),
        phase: "build".to_string(),
        agent: agent.to_string(),
        title: title.to_string(),
        depends_on: depends_on.iter().map(|s| s.to_string()).collect(),
        detail: Some(title.to_string()),
        artifact: None,
    }
}

fn req(fx: &Fixture, operation_id: &str, nodes: Vec<InlinePlanNode>) -> DispatchPlanRequest {
    DispatchPlanRequest {
        operation_id: operation_id.to_string(),
        parent_thread_id: Some(fx.parent_thread_id.clone()),
        parent_run_id: None,
        dispatcher_agent_id: None,
        source_path: None,
        source: None,
        nodes: Some(nodes),
        goal: Some("Spawn test".to_string()),
        title: Some("Spawn test".to_string()),
    }
}

async fn wait_until<F>(timeout: Duration, mut pred: F)
where
    F: FnMut() -> bool,
{
    let start = Instant::now();
    while start.elapsed() < timeout {
        if pred() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("condition not reached in time");
}

fn child_threads(snapshot: &PlanRunSnapshot) -> Vec<String> {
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

    let cycle = fx.dispatch(req(
        &fx,
        "op_cycle",
        vec![node("a", "ada", "A", &["b"]), node("b", "ada", "B", &["a"])],
    ));
    assert!(cycle.is_err(), "{cycle:?}");

    let missing = fx.dispatch(req(
        &fx,
        "op_missing",
        vec![node("solo", "ghost", "Missing", &[])],
    ));
    assert!(missing.is_err(), "{missing:?}");

    let worker = dispatch_plan(
        &fx.turns,
        &fx.space_id,
        &fx.space_dir,
        "ada",
        &req(&fx, "op_worker", vec![node("solo", "ada", "Nope", &[])]),
    );
    assert!(worker.is_err(), "{worker:?}");

    assert!(fx.storage.list_plan_runs(&fx.space_id).unwrap().is_empty());
    assert_eq!(fx.storage.list_threads(&fx.space_id).unwrap().len(), before);
}

#[tokio::test]
async fn valid_plan_returns_handles_immediately_with_one_thread_per_started_node() {
    let fx = Fixture::new(250);
    fx.add_agent("ada", "Ada");
    let started = Instant::now();
    let run = fx
        .dispatch(req(
            &fx,
            "op_handles",
            vec![node("build", "ada", "Build it", &[])],
        ))
        .unwrap();
    assert!(started.elapsed() < Duration::from_millis(200));
    assert_eq!(run.nodes.len(), 1);
    assert_eq!(run.nodes[0].state, "running");
    let thread_id = run.nodes[0].child_thread_id.clone().expect("child thread");
    assert!(run.nodes[0].attempt_id.is_some());
    assert!(run.nodes[0].child_run_id.is_some());
    let snap = fx
        .storage
        .get_thread_snapshot(&fx.space_id, &thread_id)
        .unwrap();
    assert_eq!(snap.thread.id, thread_id);
    assert_ne!(snap.thread.id, fx.parent_thread_id);
}

#[tokio::test]
async fn independent_ready_nodes_can_both_start() {
    let fx = Fixture::new(80);
    fx.add_agent("ada", "Ada");
    fx.add_agent("milo", "Milo");
    let run = fx
        .dispatch(req(
            &fx,
            "op_parallel",
            vec![
                node("design", "milo", "Design", &[]),
                node("signup", "ada", "Signup", &[]),
            ],
        ))
        .unwrap();
    let running: Vec<_> = run.nodes.iter().filter(|n| n.state == "running").collect();
    assert_eq!(running.len(), 2);
    assert_eq!(child_threads(&run).len(), 2);
}

#[tokio::test]
async fn dependent_node_waits_for_predecessor_success() {
    let fx = Fixture::new(40);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(req(
            &fx,
            "op_deps",
            vec![
                node("scope", "polvo", "Scope", &[]),
                node("build", "ada", "Build", &["scope"]),
            ],
        ))
        .unwrap();
    let scope = run.nodes.iter().find(|n| n.node_id == "scope").unwrap();
    let build = run.nodes.iter().find(|n| n.node_id == "build").unwrap();
    assert_eq!(scope.state, "running");
    assert_eq!(build.state, "blocked");
    assert!(build.child_thread_id.is_none());

    wait_until(Duration::from_secs(5), || {
        let snap = fx.snapshot(&run.plan_run_id);
        snap.nodes
            .iter()
            .find(|n| n.node_id == "build")
            .map(|n| n.child_thread_id.is_some())
            .unwrap_or(false)
    })
    .await;
    let later = fx.snapshot(&run.plan_run_id);
    let scope = later.nodes.iter().find(|n| n.node_id == "scope").unwrap();
    let build = later.nodes.iter().find(|n| n.node_id == "build").unwrap();
    assert_eq!(scope.state, "succeeded");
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
            "parent_msg",
            &fx.parent_thread_id,
            secret,
            &hash,
        )
        .unwrap();
    let _ = enq;
    let run = fx
        .dispatch(req(
            &fx,
            "op_child",
            vec![node("solo", "ada", "Independent task", &[])],
        ))
        .unwrap();
    let child_id = run.nodes[0].child_thread_id.clone().unwrap();
    wait_until(Duration::from_secs(5), || {
        fx.storage
            .get_thread_snapshot(&fx.space_id, &child_id)
            .map(|s| s.messages.iter().any(|m| m.role == "user"))
            .unwrap_or(false)
    })
    .await;
    let child = fx
        .storage
        .get_thread_snapshot(&fx.space_id, &child_id)
        .unwrap();
    let parent = fx
        .storage
        .get_thread_snapshot(&fx.space_id, &fx.parent_thread_id)
        .unwrap();
    assert!(parent.messages.iter().any(|m| m.text.contains(secret)));
    assert!(!child.messages.iter().any(|m| m.text.contains(secret)));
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
            "polvo",
            &fx.wiki,
            "delegate_task",
            &json!({ "agent": "ada", "task": "Work" }),
            ScopedToolExtras {
                storage: Some(&fx.storage),
                thread_id: Some(&fx.parent_thread_id),
                run_id: None,
                plans: Some(&fx.turns.plan_caller()),
            },
        );
        assert!(!outcome.is_error, "{:?}", outcome.output);
        outcome.output["plan_run_id"].as_str().unwrap().to_string()
    };
    let slow_plan = delegate(&slow);
    let fast_plan = delegate(&fast);
    wait_until(Duration::from_secs(5), || {
        fast.snapshot(&fast_plan).status == "succeeded"
    })
    .await;
    assert_eq!(slow.snapshot(&slow_plan).nodes[0].state, "running");
}

#[tokio::test]
async fn worker_cannot_submit_plan() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    let outcome = execute_scoped_tool_with(
        &fx.space_id,
        &fx.space_dir,
        "ada",
        &fx.wiki,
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
            thread_id: Some(&fx.parent_thread_id),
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
            parent_thread_id: Some(fx.parent_thread_id.clone()),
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
        .dispatch(req(
            &fx,
            "op_notify",
            vec![node("solo", "ada", "Finish me", &[])],
        ))
        .unwrap();
    wait_until(Duration::from_secs(5), || {
        fx.snapshot(&run.plan_run_id).nodes[0].state == "succeeded"
    })
    .await;
    let notes = fx
        .storage
        .list_plan_notifications(&fx.space_id, &run.plan_run_id)
        .unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].node_id, "solo");

    let events = match fx.storage.get_events_after(&fx.space_id, 0).unwrap() {
        polvo::storage::EventsReplay::Events(evts) => evts,
        other => panic!("unexpected replay {other:?}"),
    };
    let finished: Vec<_> = events
        .iter()
        .filter(|e| e.kind == "plan.child_finished")
        .collect();
    assert_eq!(finished.len(), 1);
    assert_eq!(finished[0].thread_id, fx.parent_thread_id);
    assert_eq!(finished[0].data["attempt_id"], notes[0].attempt_id);
}

#[tokio::test]
async fn duplicate_dispatch_with_same_operation_id_does_not_duplicate_threads() {
    let fx = Fixture::new(40);
    fx.add_agent("ada", "Ada");
    let first = fx
        .dispatch(req(&fx, "op_idem", vec![node("solo", "ada", "Once", &[])]))
        .unwrap();
    let threads_after_first = fx.storage.list_threads(&fx.space_id).unwrap().len();
    let second = fx
        .dispatch(req(&fx, "op_idem", vec![node("solo", "ada", "Once", &[])]))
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
                "parent_thread_id": fx.parent_thread_id,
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
    let project = fx._tmp.path().join("atlas");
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
            &project.to_string_lossy(),
            "ordinary_folder",
        )
        .unwrap();

    let run = fx
        .dispatch(DispatchPlanRequest {
            operation_id: "op_project_path".to_string(),
            parent_thread_id: Some(fx.parent_thread_id.clone()),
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
                "parent_thread_id": fx.parent_thread_id,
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
                fx.space_id, fx.parent_thread_id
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
            .all(|thread| thread.agent_id == "polvo")
    );
    assert!(space.agents.iter().all(|agent| agent.id == "polvo"));
}
