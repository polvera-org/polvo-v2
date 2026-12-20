use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use axum::body::Body;
use http::{Request, StatusCode, header};
use polvo::auth::AuthService;
use polvo::events::EventHub;
use polvo::http::{AppState, build_router};
use polvo::plans::dispatch_plan;
use polvo::runtime::{Runtime, RuntimeEvent, TurnRequest};
use polvo::spaces::create_agent::create_specialist_agent;
use polvo::spaces::git::git_run;
use polvo::spaces::schema::bootstrap_space;
use polvo::storage::Storage;
use polvo::types::{CreateAgentRequest, DispatchPlanRequest, InlinePlanNode, RunOutcome};
use polvo::wiki::WikiIndexManager;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::sync::{Barrier, Notify, mpsc};
use tower::ServiceExt;

/// Finishes no turn until two turns run at the same time.
struct TwoAtOnceRuntime {
    both_running: Barrier,
    project_dirs: Mutex<Vec<String>>,
}

impl TwoAtOnceRuntime {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            both_running: Barrier::new(2),
            project_dirs: Mutex::new(Vec::new()),
        })
    }

    fn project_dirs(&self) -> Vec<String> {
        self.project_dirs.lock().unwrap().clone()
    }
}

#[async_trait]
impl Runtime for TwoAtOnceRuntime {
    async fn run_turn(&self, req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>) {
        let _ = sink.send(RuntimeEvent::RunStarted).await;
        self.project_dirs.lock().unwrap().push(req.project_dir);
        self.both_running.wait().await;
        let _ = sink.send(succeeded()).await;
    }

    async fn cancel(&self, _run_id: &str) {}
}

/// Reports the end of a turn, then stays open until the test releases it.
#[derive(Default)]
struct SlowToCloseRuntime {
    reported: AtomicUsize,
    release: Notify,
}

#[async_trait]
impl Runtime for SlowToCloseRuntime {
    async fn run_turn(&self, _req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>) {
        let _ = sink.send(RuntimeEvent::RunStarted).await;
        let _ = sink.send(succeeded()).await;
        self.reported.fetch_add(1, Ordering::SeqCst);
        self.release.notified().await;
    }

    async fn cancel(&self, _run_id: &str) {}
}

fn succeeded() -> RuntimeEvent {
    RuntimeEvent::RunFinished {
        outcome: RunOutcome::Succeeded,
        error: None,
    }
}

struct Space {
    tmp: TempDir,
    project: PathBuf,
    storage: Storage,
    hub: EventHub,
    runtime: Arc<dyn Runtime>,
    id: String,
    app: axum::Router,
    bearer: String,
}

impl Space {
    fn new(runtime: Arc<dyn Runtime>, prepare: impl FnOnce(&Path)) -> Self {
        let tmp = TempDir::new().unwrap();
        let project = tmp.path().join("project");
        prepare(&project);
        let data_dir = tmp.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let storage = Storage::open(&data_dir.join("polvo.sqlite3")).unwrap();
        let (rec, _) = storage
            .register_or_open_space(
                &project.to_string_lossy(),
                "portable",
                "Overlap",
                "polvo",
                "model",
            )
            .unwrap();
        let (auth, _) = AuthService::initialize(&data_dir, 4141, false).unwrap();
        let bearer = auth.install_key().to_string();
        let hub = EventHub::new();
        let app = build_router(AppState {
            storage: storage.clone(),
            auth,
            hub: hub.clone(),
            runtime: runtime.clone(),
            wiki_index: WikiIndexManager::new(data_dir.join("wiki-index")),
            secrets: polvo::broker::SecretStore::open_or_create(&data_dir).unwrap(),
            oauth: polvo::oauth::OAuthHub::new(data_dir.clone()),
            broker: None,
            data_dir_writable: true,
            runtime_mode: "test".to_string(),
            web_dist_dir: tmp.path().join("dist"),
        });
        Self {
            tmp,
            project,
            storage,
            hub,
            runtime,
            id: rec.id,
            app,
            bearer,
        }
    }

    fn new_thread(&self, title: &str) -> String {
        self.storage
            .create_thread(&self.id, "polvo", title)
            .unwrap()
            .id
    }

    async fn send(&self, thread_id: &str, request_id: &str) -> (StatusCode, Value) {
        let body = json!({
            "v": 1,
            "command": "send",
            "space_id": self.id,
            "thread_id": thread_id,
            "request_id": request_id,
            "text": "hello"
        });
        let request = Request::builder()
            .method("POST")
            .uri(format!("/api/v1/spaces/{}/commands", self.id))
            .header(header::HOST, "127.0.0.1:4141")
            .header(header::AUTHORIZATION, format!("Bearer {}", self.bearer))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
            .await
            .unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    fn run_statuses(&self, thread_id: &str) -> Vec<String> {
        self.storage
            .get_thread_snapshot(&self.id, thread_id)
            .unwrap()
            .runs
            .into_iter()
            .map(|run| run.status)
            .collect()
    }

    async fn run_two_chats(&self) {
        let first = self.new_thread("First");
        let second = self.new_thread("Second");
        assert_eq!(self.send(&first, "q1").await.0, StatusCode::OK);
        assert_eq!(self.send(&second, "q2").await.0, StatusCode::OK);
        wait_until(|| {
            self.run_statuses(&first) == ["succeeded"]
                && self.run_statuses(&second) == ["succeeded"]
        })
        .await;
    }

    fn assert_turns_used_the_live_folder(&self, runtime: &TwoAtOnceRuntime) {
        let live = self.project.to_string_lossy().to_string();
        assert_eq!(runtime.project_dirs(), vec![live.clone(), live]);
        assert!(!self.tmp.path().join(".polvo-git-checkouts").exists());
    }
}

async fn wait_until(mut reached: impl FnMut() -> bool) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if reached() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("condition not reached in time");
}

#[tokio::test]
async fn thread_accepts_the_next_message_only_after_the_runtime_returns() {
    let runtime = Arc::new(SlowToCloseRuntime::default());
    let space = Space::new(runtime.clone(), |dir| std::fs::create_dir_all(dir).unwrap());
    let thread = space.new_thread("Chat");

    assert_eq!(space.send(&thread, "q1").await.0, StatusCode::OK);
    wait_until(|| runtime.reported.load(Ordering::SeqCst) == 1).await;
    tokio::time::sleep(Duration::from_millis(50)).await;

    let (status, body) = space.send(&thread, "q2").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "run_active");

    runtime.release.notify_one();
    wait_until(|| space.run_statuses(&thread) == ["succeeded"]).await;
    assert_eq!(space.send(&thread, "q3").await.0, StatusCode::OK);
}

/// A repository with a remote and a `verify.sh` that leaves a marker if anything runs it.
fn repo_with_remote(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    git_run(dir, &["init", "-b", "main"]).unwrap();
    std::fs::write(dir.join("app.txt"), "committed\n").unwrap();
    std::fs::write(dir.join("verify.sh"), "#!/bin/sh\ntouch ../verify-ran\n").unwrap();
    git_run(dir, &["add", "-A"]).unwrap();
    git_run(
        dir,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@local",
            "commit",
            "-m",
            "base",
        ],
    )
    .unwrap();
    let remote = dir.with_file_name("remote.git");
    std::fs::create_dir_all(&remote).unwrap();
    git_run(&remote, &["init", "--bare"]).unwrap();
    git_run(dir, &["remote", "add", "origin", "../remote.git"]).unwrap();
}

/// Everything a turn must leave alone: commits, branches, staged files and the remote.
fn git_state(space: &Space) -> [String; 3] {
    [
        git_run(&space.project, &["for-each-ref"]).unwrap(),
        git_run(&space.project, &["status", "--porcelain"]).unwrap(),
        git_run(
            &space.project.with_file_name("remote.git"),
            &["for-each-ref"],
        )
        .unwrap(),
    ]
}

#[tokio::test]
async fn two_chats_in_one_space_overlap_with_a_clean_repo() {
    let runtime = TwoAtOnceRuntime::new();
    let space = Space::new(runtime.clone(), repo_with_remote);
    let before = git_state(&space);

    space.run_two_chats().await;

    space.assert_turns_used_the_live_folder(&runtime);
    assert_eq!(git_state(&space), before);
    assert!(!space.tmp.path().join("verify-ran").exists());
}

#[tokio::test]
async fn two_chats_in_one_space_overlap_with_uncommitted_files() {
    let runtime = TwoAtOnceRuntime::new();
    let space = Space::new(runtime.clone(), |dir| {
        repo_with_remote(dir);
        std::fs::write(dir.join("app.txt"), "changed\n").unwrap();
        std::fs::write(dir.join("staged.txt"), "staged\n").unwrap();
        git_run(dir, &["add", "staged.txt"]).unwrap();
        std::fs::write(dir.join("new.txt"), "new\n").unwrap();
    });
    let before = git_state(&space);
    assert_eq!(before[1], " M app.txt\nA  staged.txt\n?? new.txt\n");

    space.run_two_chats().await;

    space.assert_turns_used_the_live_folder(&runtime);
    assert_eq!(git_state(&space), before);
    assert!(!space.tmp.path().join("verify-ran").exists());
}

#[tokio::test]
async fn two_chats_overlap_in_a_folder_without_git() {
    let runtime = TwoAtOnceRuntime::new();
    let space = Space::new(runtime.clone(), |dir| std::fs::create_dir_all(dir).unwrap());

    space.run_two_chats().await;

    space.assert_turns_used_the_live_folder(&runtime);
    assert!(!space.project.join(".git").exists());
}

#[tokio::test]
async fn sibling_plan_nodes_overlap_with_uncommitted_files() {
    let runtime = TwoAtOnceRuntime::new();
    let space = Space::new(runtime.clone(), |dir| {
        bootstrap_space(dir, "Siblings").unwrap();
        std::fs::write(dir.join("wiki/unfinished.md"), "draft\n").unwrap();
    });
    create_specialist_agent(
        &space.project,
        &space.id,
        "polvo",
        &CreateAgentRequest {
            id: Some("ada".to_string()),
            name: "Ada".to_string(),
            purpose: Some("Research".to_string()),
            ..Default::default()
        },
        Some(&space.storage),
    )
    .unwrap();
    let node = |id: &str| InlinePlanNode {
        id: id.to_string(),
        phase: "build".to_string(),
        agent: "ada".to_string(),
        title: id.to_string(),
        depends_on: Vec::new(),
        detail: None,
        artifact: None,
    };

    let plan = dispatch_plan(
        &space.storage,
        &space.hub,
        space.runtime.clone(),
        &space.id,
        &space.project,
        "polvo",
        &DispatchPlanRequest {
            operation_id: "op_siblings".to_string(),
            parent_thread_id: None,
            parent_run_id: None,
            dispatcher_agent_id: None,
            source_path: None,
            source: None,
            nodes: Some(vec![node("left"), node("right")]),
            goal: None,
            title: Some("Siblings".to_string()),
        },
    )
    .unwrap();

    wait_until(|| {
        space
            .storage
            .store()
            .get_plan_run(&space.id, &plan.plan_run_id)
            .unwrap()
            .unwrap()
            .nodes
            .iter()
            .all(|n| n.state == "succeeded")
    })
    .await;
    space.assert_turns_used_the_live_folder(&runtime);
}
