use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use http::{Request, StatusCode, header};
use polvo::auth::AuthService;
use polvo::events::EventHub;
use polvo::http::{AppState, build_router};
use polvo::plans::{
    dispatch_plan, install_plan_runtime, reconcile_interrupted_plans, schedule_ready_work,
};
use polvo::runtime::{Runtime, ScriptedRuntime};
use polvo::spaces::create_agent::create_specialist_agent;
use polvo::spaces::schema::{bootstrap_space, load_and_validate_space};
use polvo::storage::Storage;
use polvo::types::{CreateAgentRequest, DispatchPlanRequest, InlinePlanNode, PlanRunSnapshot};
use polvo::wiki::WikiIndexManager;
use serde_json::json;
use tempfile::TempDir;
use tower::ServiceExt;

struct Fixture {
    _tmp: TempDir,
    db_path: PathBuf,
    space_dir: PathBuf,
    storage: Storage,
    space_id: String,
    parent_thread_id: String,
    hub: EventHub,
    runtime: Arc<dyn Runtime>,
    app: axum::Router,
    bearer: String,
}

impl Fixture {
    fn new(delay_ms: u64) -> Self {
        let tmp = TempDir::new().unwrap();
        let space_dir = tmp.path().join("space");
        bootstrap_space(&space_dir, "Phase 6 Schedule").unwrap();
        let loaded = load_and_validate_space(&space_dir, "pending").unwrap();
        let data_dir = tmp.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let db_path = data_dir.join("polvo.sqlite3");
        let storage = Storage::open(&db_path).unwrap();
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
        let runtime: Arc<dyn Runtime> = Arc::new(ScriptedRuntime::new(delay_ms));
        install_plan_runtime(runtime.clone(), hub.clone());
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
            runtime: runtime.clone(),
            wiki_index: wiki,
            secrets,
            oauth: polvo::oauth::OAuthHub::new(data_dir.clone()),
            broker: None,
            data_dir_writable: true,
            runtime_mode: "scripted".to_string(),
            web_dist_dir: tmp.path().join("dist"),
        };
        Self {
            _tmp: tmp,
            db_path,
            space_dir,
            storage,
            space_id: rec.id,
            parent_thread_id: parent.id,
            hub,
            runtime,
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
        dispatch_plan(
            &self.storage,
            &self.hub,
            self.runtime.clone(),
            &self.space_id,
            &self.space_dir,
            "polvo",
            &req,
        )
    }

    fn snapshot(&self, plan_run_id: &str) -> PlanRunSnapshot {
        self.storage
            .store()
            .get_plan_run(&self.space_id, plan_run_id)
            .unwrap()
            .unwrap()
    }

    fn node_state<'a>(&self, snapshot: &'a PlanRunSnapshot, node_id: &str) -> &'a str {
        snapshot
            .nodes
            .iter()
            .find(|n| n.node_id == node_id)
            .unwrap()
            .state
            .as_str()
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
        goal: Some("Schedule test".to_string()),
        title: Some("Schedule test".to_string()),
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

fn fail_running_node(fx: &Fixture, plan_run_id: &str, node_id: &str) {
    let snap = fx.snapshot(plan_run_id);
    let node = snap.nodes.iter().find(|n| n.node_id == node_id).unwrap();
    let attempt_id = node.attempt_id.clone().expect("running attempt");
    fx.storage
        .store()
        .finish_attempt(&attempt_id, "failed", "forced failure")
        .unwrap();
    schedule_ready_work(&fx.storage, &fx.hub, fx.runtime.clone(), &fx.space_id).unwrap();
}

#[tokio::test]
async fn failed_branch_does_not_block_unrelated_sibling() {
    let fx = Fixture::new(250);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(req(
            &fx,
            "op_sibling",
            vec![
                node("left", "ada", "Left", &[]),
                node("right", "ada", "Right", &[]),
                node("join", "ada", "Join", &["left"]),
            ],
        ))
        .unwrap();
    fail_running_node(&fx, &run.plan_run_id, "left");
    wait_until(Duration::from_secs(5), || {
        fx.node_state(&fx.snapshot(&run.plan_run_id), "right") == "succeeded"
    })
    .await;
    let later = fx.snapshot(&run.plan_run_id);
    assert_eq!(fx.node_state(&later, "left"), "failed");
    assert_eq!(fx.node_state(&later, "right"), "succeeded");
}

#[tokio::test]
async fn dependents_of_failed_node_stay_blocked() {
    let fx = Fixture::new(250);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(req(
            &fx,
            "op_blocked",
            vec![
                node("left", "ada", "Left", &[]),
                node("right", "ada", "Right", &[]),
                node("join", "ada", "Join", &["left"]),
            ],
        ))
        .unwrap();
    fail_running_node(&fx, &run.plan_run_id, "left");
    wait_until(Duration::from_secs(5), || {
        fx.node_state(&fx.snapshot(&run.plan_run_id), "right") == "succeeded"
    })
    .await;
    let later = fx.snapshot(&run.plan_run_id);
    let join = later.nodes.iter().find(|n| n.node_id == "join").unwrap();
    assert_eq!(join.state, "blocked");
    assert!(join.child_thread_id.is_none());
    assert!(join.attempt_id.is_none());
    assert_eq!(later.status, "failed");
}

#[tokio::test]
async fn two_graphs_share_worker_cap_fairly() {
    let fx = Fixture::new(350);
    fx.add_agent("ada", "Ada");
    let graph_a = fx
        .dispatch(req(
            &fx,
            "op_fair_a",
            vec![
                node("a1", "ada", "A1", &[]),
                node("a2", "ada", "A2", &[]),
                node("a3", "ada", "A3", &[]),
                node("a4", "ada", "A4", &[]),
            ],
        ))
        .unwrap();
    let running_a = graph_a
        .nodes
        .iter()
        .filter(|n| n.state == "running")
        .count();
    assert_eq!(running_a, 3);
    let graph_b = fx
        .dispatch(req(&fx, "op_fair_b", vec![node("b1", "ada", "B1", &[])]))
        .unwrap();
    assert_eq!(fx.node_state(&graph_b, "b1"), "ready");
    let first_a = graph_a.nodes.iter().find(|n| n.state == "running").unwrap();
    fx.storage
        .store()
        .finish_attempt(
            first_a.attempt_id.as_deref().unwrap(),
            "succeeded",
            "freed slot",
        )
        .unwrap();
    schedule_ready_work(&fx.storage, &fx.hub, fx.runtime.clone(), &fx.space_id).unwrap();
    let later_a = fx.snapshot(&graph_a.plan_run_id);
    let later_b = fx.snapshot(&graph_b.plan_run_id);
    assert_eq!(fx.node_state(&later_b, "b1"), "running");
    let a4 = later_a.nodes.iter().find(|n| n.node_id == "a4").unwrap();
    assert_eq!(a4.state, "ready");
    assert!(a4.child_thread_id.is_none());
}

#[tokio::test]
async fn retry_creates_new_attempt_and_keeps_failed_evidence() {
    let fx = Fixture::new(250);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(req(&fx, "op_retry", vec![node("solo", "ada", "Solo", &[])]))
        .unwrap();
    let first_attempt = run.nodes[0].attempt_id.clone().unwrap();
    fail_running_node(&fx, &run.plan_run_id, "solo");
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
        .store()
        .list_attempts(&fx.space_id, &run.plan_run_id)
        .unwrap();
    assert_eq!(attempts.len(), 2);
    assert_eq!(attempts[0].id, first_attempt);
    assert_eq!(attempts[0].state, "failed");
    assert_eq!(attempts[1].id, second_attempt);
}

#[tokio::test]
async fn cancel_stops_descendants_and_prevents_late_launch() {
    let fx = Fixture::new(400);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(req(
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
    assert_eq!(later.status, "cancelled");
    assert_eq!(fx.node_state(&later, "root"), "cancelled");
    assert_eq!(fx.node_state(&later, "child"), "cancelled");
    let child = later.nodes.iter().find(|n| n.node_id == "child").unwrap();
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
        .dispatch(req(
            &fx,
            "op_restart",
            vec![
                node("n1", "ada", "N1", &[]),
                node("n2", "ada", "N2", &[]),
                node("n3", "ada", "N3", &[]),
                node("n4", "ada", "N4", &[]),
            ],
        ))
        .unwrap();
    let claimed: Vec<_> = run
        .nodes
        .iter()
        .filter(|n| n.attempt_id.is_some())
        .map(|n| (n.node_id.clone(), n.attempt_id.clone().unwrap()))
        .collect();
    assert_eq!(claimed.len(), 3);
    let ready = run
        .nodes
        .iter()
        .find(|n| n.state == "ready")
        .unwrap()
        .node_id
        .clone();

    let restarted = Storage::open(&fx.db_path).unwrap();
    restarted.mark_interrupted_on_startup().unwrap();
    reconcile_interrupted_plans(&restarted).unwrap();
    let after = restarted
        .store()
        .get_plan_run(&fx.space_id, &run.plan_run_id)
        .unwrap()
        .unwrap();
    for (node_id, attempt_id) in &claimed {
        let node = after.nodes.iter().find(|n| n.node_id == *node_id).unwrap();
        assert_eq!(node.state, "failed");
        assert_eq!(node.attempt_id.as_deref(), Some(attempt_id.as_str()));
    }
    let attempts = restarted
        .store()
        .list_attempts(&fx.space_id, &run.plan_run_id)
        .unwrap();
    assert_eq!(attempts.len(), 3);
    assert!(attempts.iter().all(|a| a.state == "interrupted"));

    let resume_runtime: Arc<dyn Runtime> = Arc::new(ScriptedRuntime::new(20));
    schedule_ready_work(&restarted, &fx.hub, resume_runtime, &fx.space_id).unwrap();
    let resumed = restarted
        .store()
        .get_plan_run(&fx.space_id, &run.plan_run_id)
        .unwrap()
        .unwrap();
    for (node_id, attempt_id) in &claimed {
        let node = resumed
            .nodes
            .iter()
            .find(|n| n.node_id == *node_id)
            .unwrap();
        assert_eq!(node.attempt_id.as_deref(), Some(attempt_id.as_str()));
        assert_eq!(node.state, "failed");
    }
    let ready_node = resumed.nodes.iter().find(|n| n.node_id == ready).unwrap();
    assert!(ready_node.attempt_id.is_some());
    let attempts = restarted
        .store()
        .list_attempts(&fx.space_id, &run.plan_run_id)
        .unwrap();
    assert_eq!(attempts.len(), 4);
}

#[tokio::test]
async fn duplicate_completion_and_notification_remain_once_only() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    let run = fx
        .dispatch(req(
            &fx,
            "op_once",
            vec![node("solo", "ada", "Finish once", &[])],
        ))
        .unwrap();
    wait_until(Duration::from_secs(5), || {
        fx.snapshot(&run.plan_run_id).nodes[0].state == "succeeded"
    })
    .await;
    let attempt_id = fx.snapshot(&run.plan_run_id).nodes[0]
        .attempt_id
        .clone()
        .unwrap();
    fx.storage
        .store()
        .finish_attempt(&attempt_id, "failed", "late duplicate")
        .unwrap();
    let notes = fx
        .storage
        .store()
        .list_plan_notifications(&fx.space_id, &run.plan_run_id)
        .unwrap();
    assert_eq!(notes.len(), 1);
    let recorded = fx
        .storage
        .store()
        .record_parent_notification(&polvo::types::NewPlanNotification {
            space_id: fx.space_id.clone(),
            plan_run_id: run.plan_run_id.clone(),
            attempt_id: attempt_id.clone(),
            parent_thread_id: Some(fx.parent_thread_id.clone()),
            parent_run_id: None,
            node_id: "solo".to_string(),
            payload: json!({ "attempt_id": attempt_id }),
        })
        .unwrap();
    assert!(recorded.is_none());
    let notes = fx
        .storage
        .store()
        .list_plan_notifications(&fx.space_id, &run.plan_run_id)
        .unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(fx.snapshot(&run.plan_run_id).nodes[0].state, "succeeded");
}
