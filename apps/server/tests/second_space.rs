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

impl SecondSpace {
    async fn create_chat(&self, agent: &str, title: &str) -> (StatusCode, Value) {
        let uri = format!("/api/v1/spaces/{}/threads", self.id);
        let body = json!({ "agent_id": agent, "title": title });
        self.server.http("POST", &uri, Some(body)).await
    }

    /// How many `agents` rows and chats all spaces have.
    fn rows_and_chats(&self) -> (usize, usize) {
        let spaces = self.server.storage.list_spaces().unwrap();
        let rows = spaces.iter().map(|space| space.agents.len()).sum();
        (rows, spaces.iter().map(|space| space.threads.len()).sum())
    }
}

#[tokio::test]
async fn a_chat_is_created_only_for_an_agent_of_the_space() {
    let space = SecondSpace::new().await;
    let spaces = space.server.storage.list_spaces().unwrap();
    let first = &spaces.iter().find(|one| one.id != space.id).unwrap().id;
    let before = space.rows_and_chats();
    for agent in ["nobody", "", &format!("{first}:polvo")] {
        for title in ["Main", "Notes"] {
            let (status, answer) = space.create_chat(agent, title).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{agent}: {answer}");
            assert_eq!(answer["error"]["code"], "agent_not_found");
        }
    }
    assert_eq!(space.rows_and_chats(), before);

    // An agent whose folder was just written has no row yet.
    let folder = space.server.tmp.path().join("two/agents/nuva");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("agent.yaml"), "id: nuva\nname: Nuva\n").unwrap();
    let (status, chat) = space.create_chat("nuva", "Main").await;
    assert_eq!(status, StatusCode::OK, "{chat}");
    assert_eq!(chat["agent_id"], "nuva");
    assert_eq!(space.rows_and_chats(), (before.0 + 1, before.1 + 1));
}

#[tokio::test]
async fn a_created_chat_has_the_plain_id_of_its_agent() {
    let space = SecondSpace::new().await;
    let long = format!("{}:polvo", space.id);
    for title in ["Main", "Notes"] {
        let (status, chat) = space.create_chat(&long, title).await;
        assert_eq!(status, StatusCode::OK, "{chat}");
        assert_eq!(chat["agent_id"], "polvo", "{title}");
    }
    // The first chat of an agent is a new one, also when it is the main chat.
    let (_, chat) = space
        .create_chat(&format!("{}:ada", space.id), "Main")
        .await;
    assert_eq!(chat["agent_id"], "ada");
}

/// `--dev-space` makes such a space, and so did builds from before spaces had folders.
#[tokio::test]
async fn a_space_without_a_folder_gets_its_chats() {
    let server = Server::new(0);
    let (space, main) = server.storage.upsert_dev_space("dev", "", "").unwrap();
    let uri = format!("/api/v1/spaces/{}/threads", space.id);
    for title in ["Main", "Notes"] {
        let body = json!({ "agent_id": space.agents[0].id, "title": title });
        let (status, chat) = server.http("POST", &uri, Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{chat}");
        assert_eq!(chat["agent_id"], space.agents[0].id.as_str());
        assert_eq!(chat["id"] == main.as_str(), title == "Main");
    }
}

#[tokio::test]
async fn a_broken_agent_file_refuses_only_the_chats_of_that_agent() {
    let space = SecondSpace::new().await;
    let root = space.server.tmp.path().join("two");
    add_agent(&space.server.storage, &root, &space.id, "bob", "Bob");
    std::fs::write(root.join("agents/ada/agent.yaml"), "id: [").unwrap();
    let before = space.rows_and_chats();
    let (status, answer) = space.create_chat("ada", "Main").await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{answer}");
    assert_eq!(answer["error"]["code"], "agent_not_found");
    let message = answer["error"]["message"].as_str().unwrap();
    let sentence = "The agent `ada` cannot be loaded. Invalid YAML in agents/ada/agent.yaml: ";
    assert!(message.starts_with(sentence), "{message}");
    assert_eq!(space.rows_and_chats(), before);

    for agent in ["polvo", "bob"] {
        let (status, chat) = space.create_chat(agent, "Main").await;
        assert_eq!(status, StatusCode::OK, "{agent}: {chat}");
    }
}

/// Older builds made a row and a chat for any id that was sent.
#[tokio::test]
async fn a_space_with_a_chat_of_an_unknown_agent_still_works() {
    let space = SecondSpace::new().await;
    let storage = &space.server.storage;
    let unknown = AgentId::from("space_other:polvo");
    let row = (unknown.clone(), unknown.to_string());
    storage.sync_space_agents(&space.id, &[row]).unwrap();
    let main = storage.main_thread(&space.id, &unknown).unwrap();
    let notes = storage.create_thread(&space.id, &unknown, "Notes").unwrap();
    let file = space.server.services.data_dir.join("polvo.sqlite3");
    let reopened = polvo::storage::Storage::open(&file).unwrap();
    assert_eq!(reopened.list_threads(&space.id).unwrap().len(), 3);

    let detail = space.ok("GET", "", None).await;
    let agents = detail["agents"].as_array().unwrap();
    assert!(agents.iter().all(|agent| agent["id"] != unknown.as_str()));
    space
        .ok("GET", &format!("/threads/{}", main.id), None)
        .await;
    let uri = format!("/api/v1/spaces/{}/threads/{}", space.id, notes.id);
    let (status, _) = space.server.http("DELETE", &uri, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    space.send("hello").await;
    space.turns_of(&["polvo"]).await;
}
