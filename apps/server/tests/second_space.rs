//! `agents.id` is global, so the rows of a second space with the same agents have the space in
//! their ids. A turn of every kind starts there as in the first one.

mod support;

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use chrono::{TimeDelta, Utc};
use http::StatusCode;
use polvo::extensions::write_built_in;
use polvo::runtime::{CrabRuntime, Runtime, RuntimeEvent, ScriptedRuntime, TurnRequest};
use polvo::types::{AgentId, RunId, RunOutcome, RunRecord, SpaceId, ThreadId};
use polvo::workflows::{dispatch_events, raise_due_schedules};
use serde_json::{Value, json};
use support::{Server, add_agent, wait_until};
use tokio::sync::mpsc::Sender;

const SOON: Duration = Duration::from_secs(30);

/// Prepares each turn as the live runtime does, then gives the scripted reply.
struct Prepared {
    live: OnceLock<CrabRuntime>,
    scripted: ScriptedRuntime,
}

#[async_trait::async_trait]
impl Runtime for Prepared {
    async fn run_turn(&self, req: TurnRequest, sink: Sender<RuntimeEvent>) {
        if let Err(error) = self.live.get().unwrap().prepare_turn(&req).await {
            let (outcome, error) = (RunOutcome::Failed, Some(error));
            let _ = sink
                .send(RuntimeEvent::RunFinished { outcome, error })
                .await;
            return;
        }
        self.scripted.run_turn(req, sink).await;
    }

    async fn cancel(&self, run_id: &RunId) {
        self.scripted.cancel(run_id).await;
    }
}

/// The second of two spaces that both have the agents `polvo` and `ada`.
struct SecondSpace {
    server: Server,
    id: SpaceId,
    chat: ThreadId,
}

impl SecondSpace {
    async fn new() -> Self {
        let runtime = Arc::new(Prepared {
            live: OnceLock::new(),
            scripted: ScriptedRuntime::new(0),
        });
        let server = Server::with_runtime(runtime.clone());
        assert!(runtime.live.set(server.live_runtime()).is_ok());
        let mut opened = Value::Null;
        for name in ["one", "two"] {
            let root = server.tmp.path().join(name);
            let body = json!({ "root_path": root, "name": name });
            let (status, space) = server.http("POST", "/api/v1/spaces", Some(body)).await;
            assert_eq!(status, StatusCode::OK, "{space}");
            let id = space["id"].as_str().unwrap().into();
            add_agent(&server.storage, &root, &id, "ada", "Ada");
            std::fs::create_dir_all(root.join("workflows")).unwrap();
            opened = space;
        }
        Self {
            id: opened["id"].as_str().unwrap().into(),
            chat: opened["threads"][0]["id"].as_str().unwrap().into(),
            server,
        }
    }

    fn save_workflow(&self, name: &str, text: &str) {
        let file = format!("two/workflows/{name}.yaml");
        std::fs::write(self.server.tmp.path().join(file), text).unwrap();
    }

    async fn ok(&self, method: &str, path: &str, body: Option<Value>) -> Value {
        let uri = format!("/api/v1/spaces/{}{path}", self.id);
        let (status, answer) = self.server.http(method, &uri, body).await;
        assert_eq!(status, StatusCode::OK, "{method} {path}: {answer}");
        answer
    }

    /// The owner writes in the main chat.
    async fn send(&self, text: &str) {
        let command = json!({
            "v": 1, "command": "send", "space_id": self.id, "thread_id": self.chat,
            "request_id": text, "text": text
        });
        self.ok("POST", "/commands", Some(command)).await;
    }

    fn runs(&self) -> Vec<RunRecord> {
        let storage = &self.server.storage;
        let threads = storage.list_threads(&self.id).unwrap();
        let runs = threads.iter().flat_map(|thread| {
            let chat = storage.get_thread_snapshot(&self.id, &thread.id);
            chat.unwrap().runs
        });
        runs.collect()
    }

    /// Waits until these agents have had one turn each, and every turn went well.
    async fn turns_of(&self, agents: &[&str]) {
        let mut wanted: Vec<AgentId> = agents.iter().map(|id| (*id).into()).collect();
        wanted.sort();
        wait_until(SOON, || {
            let runs = self.runs();
            for run in &runs {
                assert!(run.error.is_none(), "{:?}", run.error);
            }
            let mut ended: Vec<AgentId> = runs
                .into_iter()
                .filter(|run| run.outcome == Some(RunOutcome::Succeeded))
                .map(|run| run.agent_id)
                .collect();
            ended.sort();
            ended == wanted
        })
        .await;
    }
}

#[tokio::test]
async fn a_chat_with_the_main_agent_starts() {
    let space = SecondSpace::new().await;
    space.send("hello").await;
    space.turns_of(&["polvo"]).await;
    let path = format!("/threads/{}", space.chat);
    let chat = space.ok("GET", &path, None).await;
    assert_eq!(chat["thread"]["agent_id"], "polvo");
}

#[tokio::test]
async fn a_delegated_turn_starts_and_its_result_comes_back() {
    let space = SecondSpace::new().await;
    space.send("delegate to ada: Review it").await;
    space.turns_of(&["polvo", "ada", "polvo"]).await;
}

#[tokio::test]
async fn a_turn_of_a_workflow_starts_and_the_chat_is_told() {
    let space = SecondSpace::new().await;
    let steps = "steps: [{ id: look, type: agent_turn, with: { agent: ada, task: Look } }]";
    space.save_workflow("look", steps);
    space.send("run workflow look: PR 12").await;
    space.turns_of(&["polvo", "ada", "polvo"]).await;
}

#[tokio::test]
async fn a_turn_of_a_schedule_starts() {
    let space = SecondSpace::new().await;
    write_built_in(&space.server.services.data_dir).unwrap();
    let steps = "steps: [{ id: report, type: agent_turn, with: { chat: origin } }]";
    space.save_workflow("report", steps);
    let time = json!({ "days": ["mon"], "at": "08:00", "zone": "Europe/Lisbon" });
    space.ok("POST", "/schedules", Some(time)).await;
    let path = "/extensions/polvo/events/polvo.schedule-1/workflows/report";
    let read = space
        .ok("GET", &format!("{path}?agent_id=polvo"), None)
        .await;
    let approved = json!({ "agent_id": "polvo", "sha256": read["sha256"] });
    space.ok("PUT", path, Some(approved)).await;

    tokio::spawn(dispatch_events(space.server.turns.clone()));
    raise_due_schedules(&space.server.turns, Utc::now() + TimeDelta::days(8)).unwrap();
    space.turns_of(&["polvo"]).await;
}
