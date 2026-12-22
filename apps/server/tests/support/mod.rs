//! The fixture that the test files share. Each file uses a part of it.
#![allow(dead_code)]

use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::{Body, BodyDataStream};
use axum::response::Response;
use futures_util::StreamExt;
use http::{Request, StatusCode, header};
use polvo::auth::AuthService;
use polvo::http::{AppState, build_router};
use polvo::plans::{dispatch_plan, schedule_ready_work};
use polvo::runtime::crab::CrabRuntimeServices;
use polvo::runtime::{CrabRuntime, CrabRuntimeConfig, Runtime, ScriptedRuntime};
use polvo::spaces::create_agent::create_specialist_agent;
use polvo::spaces::schema::{bootstrap_space, load_and_validate_space};
use polvo::storage::Storage;
use polvo::turns::Turns;
use polvo::types::{
    AttemptState, CreateAgentRequest, DispatchPlanRequest, EventEnvelope, InlinePlanNode, NodeId,
    PlanRunId, PlanRunSnapshot, SpaceId, ThreadId,
};
use serde_json::Value;
use tempfile::TempDir;
use tokio::time::error::Elapsed;
use tower::ServiceExt;

async fn read(response: Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 2 * 1024 * 1024)
        .await
        .unwrap();
    let body =
        serde_json::from_slice(&bytes).unwrap_or_else(|_| String::from_utf8_lossy(&bytes).into());
    (status, body)
}

/// A server without spaces, in a temporary folder.
pub struct Server {
    pub tmp: TempDir,
    pub services: CrabRuntimeServices,
    pub storage: Storage,
    pub turns: Turns,
    pub app: axum::Router,
    pub bearer: String,
}

impl Server {
    pub fn new(delay_ms: u64) -> Self {
        Self::with_runtime(Arc::new(ScriptedRuntime::new(delay_ms)))
    }

    pub fn with_runtime(runtime: Arc<dyn Runtime>) -> Self {
        Self::start(runtime, false)
    }

    pub fn start(runtime: Arc<dyn Runtime>, dev: bool) -> Self {
        let tmp = TempDir::new().unwrap();
        let data_dir = tmp.path().join("data");
        let auth = AuthService::initialize(&data_dir, 4141, dev).unwrap();
        let bearer = auth.install_key().to_string();
        let services = CrabRuntimeServices::open(data_dir).unwrap();
        let state = AppState::new(auth, services.clone(), runtime, "scripted");
        Self {
            tmp,
            storage: services.storage.clone(),
            services,
            turns: state.turns.clone(),
            app: build_router(state),
            bearer,
        }
    }

    /// Sends a request as the owner. A body that is not JSON comes back as a string.
    pub async fn http(&self, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        let body = body.map_or(Body::empty(), |json| Body::from(json.to_string()));
        read(self.send(method, uri, "application/json", body).await).await
    }

    /// Uploads a file as the owner.
    pub async fn upload(&self, uri: &str, bytes: Vec<u8>) -> (StatusCode, Value) {
        let kind = "application/octet-stream";
        read(self.send("POST", uri, kind, bytes.into()).await).await
    }

    /// Sends a request as the owner and gives the answer as it is.
    pub async fn send(&self, method: &str, uri: &str, kind: &str, body: Body) -> Response {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::HOST, "127.0.0.1:4141")
            .header(header::ORIGIN, "http://127.0.0.1:4141")
            .header(header::AUTHORIZATION, format!("Bearer {}", self.bearer))
            .header(header::CONTENT_TYPE, kind)
            .body(body)
            .unwrap();
        self.app.clone().oneshot(request).await.unwrap()
    }

    /// Opens the event stream of a space, as a script does.
    pub async fn open_stream(&self, space_id: &SpaceId) -> EventStream {
        let bearer = format!("Bearer {}", self.bearer);
        self.open_stream_with(space_id, header::AUTHORIZATION, &bearer)
            .await
    }

    /// Opens the event stream of a space with one credential header.
    pub async fn open_stream_with(
        &self,
        space_id: &SpaceId,
        name: header::HeaderName,
        value: &str,
    ) -> EventStream {
        let request = Request::builder()
            .uri(format!("/api/v1/spaces/{space_id}/events"))
            .header(header::HOST, "127.0.0.1:4141")
            .header(header::ORIGIN, "http://127.0.0.1:4141")
            .header(name, value)
            .body(Body::empty())
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        EventStream(response.into_body().into_data_stream())
    }

    /// The live runtime with this server's services, without sandboxes.
    pub fn live_runtime(&self) -> CrabRuntime {
        CrabRuntime::new(CrabRuntimeConfig {
            data_dir: self.services.data_dir.clone(),
            model: "subq/test".to_string(),
            sandcrab: Default::default(),
            api_key: "test".to_string(),
        })
        .unwrap()
        .with_services(self.services.clone())
    }
}

pub struct EventStream(BodyDataStream);

impl EventStream {
    /// The next event, `None` at the end of the stream, or an error if nothing comes in time.
    pub async fn next(&mut self, timeout: Duration) -> Result<Option<EventEnvelope>, Elapsed> {
        let frame = tokio::time::timeout(timeout, self.0.next()).await?;
        Ok(frame.map(|frame| {
            let text = String::from_utf8(frame.unwrap().to_vec()).unwrap();
            serde_json::from_str(text.strip_prefix("data: ").unwrap()).unwrap()
        }))
    }
}

/// A server with one bootstrapped space and one thread.
pub struct Fixture {
    server: Server,
    pub space_dir: PathBuf,
    pub space_id: SpaceId,
    pub thread_id: ThreadId,
}

impl Deref for Fixture {
    type Target = Server;

    fn deref(&self) -> &Server {
        &self.server
    }
}

impl Fixture {
    pub fn new(delay_ms: u64) -> Self {
        Self::on(Server::new(delay_ms))
    }

    pub fn with_runtime(runtime: Arc<dyn Runtime>) -> Self {
        Self::on(Server::with_runtime(runtime))
    }

    fn on(server: Server) -> Self {
        let space_dir = server.tmp.path().join("space");
        bootstrap_space(&space_dir, "Test Space").unwrap();
        let space = load_and_validate_space(&space_dir, &"pending".into())
            .unwrap()
            .space_yaml;
        let (rec, _) = server
            .storage
            .register_or_open_space(
                &space_dir.to_string_lossy(),
                &space.id,
                &space.title,
                &space.main_agent,
                &space.default_model,
            )
            .unwrap();
        let thread = server
            .storage
            .create_thread(&rec.id, &"polvo".into(), "Chat")
            .unwrap();
        Self {
            server,
            space_dir,
            space_id: rec.id,
            thread_id: thread.id,
        }
    }

    pub fn add_agent(&self, id: &str, name: &str) {
        add_agent(&self.storage, &self.space_dir, &self.space_id, id, name);
    }

    pub fn dispatch(&self, req: DispatchPlanRequest) -> anyhow::Result<PlanRunSnapshot> {
        dispatch_plan(
            &self.turns,
            &self.space_id,
            &self.space_dir,
            &"polvo".into(),
            &req,
        )
    }

    pub fn snapshot(&self, plan_run_id: &PlanRunId) -> PlanRunSnapshot {
        self.storage
            .get_plan_run(&self.space_id, plan_run_id)
            .unwrap()
            .unwrap()
    }

    pub fn fail_running_node(&self, plan_run_id: &PlanRunId, node_id: &str) {
        let snap = self.snapshot(plan_run_id);
        let node = snap
            .nodes
            .iter()
            .find(|n| n.node_id.as_str() == node_id)
            .unwrap();
        let attempt_id = node.attempt_id.clone().expect("running attempt");
        self.storage
            .finish_attempt(&attempt_id, AttemptState::Failed, "forced failure")
            .unwrap();
        schedule_ready_work(&self.turns, &self.space_id).unwrap();
    }
}

pub fn add_agent(storage: &Storage, space_dir: &Path, space_id: &SpaceId, id: &str, name: &str) {
    let request = CreateAgentRequest {
        id: Some(id.into()),
        name: name.to_string(),
        purpose: Some(name.to_string()),
        ..Default::default()
    };
    create_specialist_agent(
        space_dir,
        space_id,
        &"polvo".into(),
        &request,
        Some(storage),
    )
    .unwrap();
}

pub fn node(id: &str, agent: &str, title: &str, depends_on: &[&str]) -> InlinePlanNode {
    InlinePlanNode {
        id: id.into(),
        phase: "build".to_string(),
        agent: agent.into(),
        title: title.to_string(),
        depends_on: depends_on.iter().copied().map(NodeId::from).collect(),
        detail: Some(title.to_string()),
        artifact: None,
    }
}

/// A plan that reports to the fixture's thread.
pub fn plan(fx: &Fixture, operation_id: &str, nodes: Vec<InlinePlanNode>) -> DispatchPlanRequest {
    DispatchPlanRequest {
        operation_id: operation_id.to_string(),
        parent_thread_id: Some(fx.thread_id.clone()),
        parent_run_id: None,
        dispatcher_agent_id: None,
        source_path: None,
        source: None,
        nodes: Some(nodes),
        goal: Some("Test plan".to_string()),
        title: Some("Test plan".to_string()),
    }
}

pub async fn wait_until(timeout: Duration, mut reached: impl FnMut() -> bool) {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if reached() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("condition not reached in time");
}
