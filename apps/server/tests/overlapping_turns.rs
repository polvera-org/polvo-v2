mod support;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use http::StatusCode;
use polvo::delegation::{TeammateTurn, start_teammate_turn};
use polvo::runtime::{Runtime, RuntimeEvent, TurnRequest};
use polvo::spaces::git::git_run;
use polvo::spaces::schema::bootstrap_space;
use polvo::types::{RequestId, RunId, RunOutcome, RunState, SpaceId, ThreadId};
use serde_json::{Value, json};
use support::{Server, add_agent, wait_until};
use tokio::sync::{Barrier, Notify, mpsc};

const LIMIT: Duration = Duration::from_secs(5);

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

    async fn cancel(&self, _run_id: &RunId) {}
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

    async fn cancel(&self, _run_id: &RunId) {}
}

fn succeeded() -> RuntimeEvent {
    RuntimeEvent::RunFinished {
        outcome: RunOutcome::Succeeded,
        error: None,
    }
}

struct Space {
    server: Server,
    project: PathBuf,
    id: SpaceId,
}

impl Space {
    fn new(runtime: Arc<dyn Runtime>, prepare: impl FnOnce(&Path)) -> Self {
        let server = Server::with_runtime(runtime);
        let project = server.tmp.path().join("project");
        prepare(&project);
        let (rec, _) = server
            .storage
            .register_or_open_space(
                &project.to_string_lossy(),
                "portable",
                "Overlap",
                &"polvo".into(),
                "model",
            )
            .unwrap();
        let polvo = ("polvo".into(), "Polvo".to_string());
        server.storage.sync_space_agents(&rec.id, &[polvo]).unwrap();
        Self {
            server,
            project,
            id: rec.id,
        }
    }

    fn new_thread(&self, title: &str) -> ThreadId {
        self.server
            .storage
            .create_thread(&self.id, &"polvo".into(), title)
            .unwrap()
            .id
    }

    async fn send(&self, thread_id: &ThreadId, request_id: &RequestId) -> (StatusCode, Value) {
        let body = json!({
            "v": 1,
            "command": "send",
            "space_id": self.id,
            "thread_id": thread_id,
            "request_id": request_id,
            "text": "hello"
        });
        let uri = format!("/api/v1/spaces/{}/commands", self.id);
        self.server.http("POST", &uri, Some(body)).await
    }

    fn run_statuses(&self, thread_id: &ThreadId) -> Vec<RunState> {
        self.server
            .storage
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
        assert_eq!(self.send(&first, &"q1".into()).await.0, StatusCode::OK);
        assert_eq!(self.send(&second, &"q2".into()).await.0, StatusCode::OK);
        wait_until(LIMIT, || {
            self.run_statuses(&first) == [RunState::Succeeded]
                && self.run_statuses(&second) == [RunState::Succeeded]
        })
        .await;
    }

    fn assert_turns_used_the_live_folder(&self, runtime: &TwoAtOnceRuntime) {
        let live = self.project.to_string_lossy().to_string();
        assert_eq!(runtime.project_dirs(), vec![live.clone(), live]);
        assert!(!self.server.tmp.path().join(".polvo-git-checkouts").exists());
    }
}

#[tokio::test]
async fn thread_accepts_the_next_message_only_after_the_runtime_returns() {
    let runtime = Arc::new(SlowToCloseRuntime::default());
    let space = Space::new(runtime.clone(), |dir| std::fs::create_dir_all(dir).unwrap());
    let thread = space.new_thread("Chat");

    assert_eq!(space.send(&thread, &"q1".into()).await.0, StatusCode::OK);
    wait_until(LIMIT, || runtime.reported.load(Ordering::SeqCst) == 1).await;
    tokio::time::sleep(Duration::from_millis(50)).await;

    // The turn has not ended for the server: the next message waits, and starts no turn.
    let (status, body) = space.send(&thread, &"q2".into()).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["queued"].is_object(), "{body}");
    assert_eq!(space.run_statuses(&thread).len(), 1);

    // Once the runtime has returned, it starts the next turn.
    runtime.release.notify_one();
    wait_until(LIMIT, || space.run_statuses(&thread).len() == 2).await;
    assert_eq!(space.run_statuses(&thread)[0], RunState::Succeeded);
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
    assert!(!space.server.tmp.path().join("verify-ran").exists());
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
    assert!(!space.server.tmp.path().join("verify-ran").exists());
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
async fn two_turns_of_one_teammate_overlap_with_uncommitted_files() {
    let runtime = TwoAtOnceRuntime::new();
    let space = Space::new(runtime.clone(), |dir| {
        bootstrap_space(dir, "Siblings").unwrap();
        std::fs::write(dir.join("wiki/unfinished.md"), "draft\n").unwrap();
    });
    add_agent(
        &space.server.storage,
        &space.project,
        &space.id,
        "ada",
        "Ada",
    );
    let parent = space.new_thread("Chat");
    let chats = ["Left", "Right"].map(|task| {
        let turn = TeammateTurn {
            agent: &"ada".into(),
            task,
            outside: None,
            artifact: None,
            from_thread_id: &parent,
            parent: Some((&parent, &"run_parent".into())),
            request_id: &format!("test:{task}").into(),
        };
        let started = start_teammate_turn(&space.server.turns, &space.id, turn);
        started.unwrap().unwrap().thread_id
    });

    wait_until(LIMIT, || {
        chats
            .iter()
            .all(|chat| space.run_statuses(chat) == [RunState::Succeeded])
    })
    .await;
    // The turn that brings the first result to the parent chat may have started too.
    let live = space.project.to_string_lossy().to_string();
    assert_eq!(runtime.project_dirs()[..2], [live.clone(), live]);
    assert!(
        !space
            .server
            .tmp
            .path()
            .join(".polvo-git-checkouts")
            .exists()
    );
}
