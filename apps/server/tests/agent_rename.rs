//! The owner gives an agent another name: its folder and its id follow, and so does all that
//! names it.

mod support;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use http::StatusCode;
use polvo::delegation::check_targets;
use polvo::runtime::{Runtime, RuntimeEvent, TurnRequest};
use polvo::spaces::git::{checkpoint_space, git_run};
use polvo::types::{AgentId, RunId, RunOutcome, RunState, ThreadId};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use support::{Fixture, add_agent, wait_until};
use tokio::sync::mpsc::Sender;

const SOON: Duration = Duration::from_secs(5);
const NOW: &str = "2026-01-01T00:00:00.000Z";

/// Notes which agent each turn is for.
#[derive(Default)]
struct WhoWorks(Mutex<Vec<AgentId>>);

#[async_trait]
impl Runtime for WhoWorks {
    async fn run_turn(&self, req: TurnRequest, sink: Sender<RuntimeEvent>) {
        self.0.lock().unwrap().push(req.agent_id);
        let _ = sink.send(RuntimeEvent::RunStarted).await;
        let _ = sink
            .send(RuntimeEvent::RunFinished {
                outcome: RunOutcome::Succeeded,
                error: None,
            })
            .await;
    }

    async fn cancel(&self, _run_id: &RunId) {}
}

impl Fixture {
    async fn patch(&self, agent: &str, body: Value) -> (StatusCode, Value) {
        let uri = format!("/api/v1/spaces/{}/agents/{agent}", self.space_id);
        self.http("PATCH", &uri, Some(body)).await
    }

    /// Saves settings of an agent. Returns its id and its name.
    async fn save(&self, agent: &str, body: Value) -> (String, String) {
        let (status, saved) = self.patch(agent, body).await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        let text = |key: &str| saved[key].as_str().unwrap().to_string();
        (text("id"), text("name"))
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.space_dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.space_dir.join(path)).unwrap()
    }

    fn yaml(&self, path: &str) -> serde_yaml::Value {
        serde_yaml::from_str(&self.read(path)).unwrap()
    }

    fn folders(&self) -> Vec<String> {
        let agents = std::fs::read_dir(self.space_dir.join("agents")).unwrap();
        let mut names: Vec<String> = agents
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn database(&self) -> Connection {
        Connection::open(self.services.data_dir.join("polvo.sqlite3")).unwrap()
    }

    fn chat(&self, agent: &str) -> ThreadId {
        let chat = (self.storage).create_thread(&self.space_id, &agent.into(), "Plans");
        chat.unwrap().id
    }

    fn agent_of(&self, chat: &ThreadId) -> AgentId {
        let chat = self.storage.get_thread_snapshot(&self.space_id, chat);
        chat.unwrap().thread.agent_id
    }

    fn has_row(&self, agent: &str) -> bool {
        let row = self.storage.has_agent_row(&self.space_id, &agent.into());
        row.unwrap()
    }

    fn propose(&self, agent: &str) {
        let sql = "INSERT INTO proposals (id, space_id, agent_id, group_id, state, content_hash, \
                   created_at, updated_at) VALUES ('p1', ?1, ?2, 'g', 'pending', 'h', ?3, ?3)";
        let row = params![self.space_id.as_str(), agent, NOW];
        self.database().execute(sql, row).unwrap();
    }
}

fn named(name: &str) -> Value {
    json!({ "name": name })
}

fn pair(id: &str, name: &str) -> (String, String) {
    (id.to_string(), name.to_string())
}

#[tokio::test]
async fn a_renamed_agent_keeps_its_chats_tasks_and_teammates() {
    let who = Arc::new(WhoWorks::default());
    let fx = Fixture::with_runtime(who.clone());
    fx.add_agent("brain", "Brain");
    fx.add_agent("ada", "Ada");
    fx.save("ada", json!({ "delegates": ["brain", "polvo"] }))
        .await;
    fx.write("agents/brain/memory/facts.md", "The sky is blue.\n");
    let task = "---\nstatus: doing\nassignee: brain # for now\n---\n# Plan\nassignee: brain\n";
    fx.write("tasks/plan/plan.md", task);
    let workflow = "steps:\n  - id: plan # first\n    type: agent_turn\n    with: { agent: brain, task: Plan. }\n";
    fx.write("workflows/plan.yaml", workflow);
    let chat = fx.chat("brain");
    fx.database()
        .execute(
            "INSERT INTO usage_records (dedupe_key, space_id, agent_id, thread_id, run_id,
                provider, account_alias, served_model, created_at)
             VALUES ('u1', ?1, 'brain', 't', 'r', 'p', 'a', 'm', ?2)",
            params![fx.space_id.as_str(), NOW],
        )
        .unwrap();

    let saved = fx.save("brain", named("Nexo")).await;
    assert_eq!(saved, pair("nexo", "Nexo"));

    assert_eq!(fx.folders(), ["ada", "nexo", "polvo"]);
    assert_eq!(fx.read("agents/nexo/memory/facts.md"), "The sky is blue.\n");
    assert_eq!(fx.yaml("agents/nexo/agent.yaml")["id"], "nexo");
    let delegates =
        |agent: &str| fx.yaml(&format!("agents/{agent}/agent.yaml"))["delegates"].clone();
    let expected: serde_yaml::Value = serde_yaml::from_str("[nexo, polvo]").unwrap();
    assert_eq!(delegates("ada"), expected);
    let assigned = task.replacen("assignee: brain #", "assignee: nexo #", 1);
    assert_eq!(fx.read("tasks/plan/plan.md"), assigned);
    let steps = workflow.replace("agent: brain", "agent: nexo");
    assert_eq!(fx.read("workflows/plan.yaml"), steps);
    let usage: String = fx
        .database()
        .query_row("SELECT agent_id FROM usage_records", [], |row| row.get(0))
        .unwrap();
    assert_eq!(usage, "nexo");
    let commit = git_run(&fx.space_dir, &["log", "-1", "--format=%s"]).unwrap();
    assert_eq!(commit.trim(), "[user] Rename agent Brain to Nexo");
    let unsaved = git_run(
        &fx.space_dir,
        &["status", "--porcelain", "agents/brain", "agents/nexo"],
    )
    .unwrap();
    assert_eq!(unsaved, "");

    // The chat goes on with the same agent, now under its new id.
    assert_eq!(fx.agent_of(&chat), AgentId::from("nexo"));
    let command = json!({
        "v": 1, "command": "send", "space_id": fx.space_id, "thread_id": chat,
        "request_id": "r1", "text": "Go on"
    });
    let uri = format!("/api/v1/spaces/{}/commands", fx.space_id);
    let (status, answer) = fx.http("POST", &uri, Some(command)).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    wait_until(SOON, || {
        let runs = fx.storage.get_thread_snapshot(&fx.space_id, &chat);
        runs.unwrap().runs[0].status == RunState::Succeeded
    })
    .await;
    assert_eq!(*who.0.lock().unwrap(), [AgentId::from("nexo")]);

    // Nobody works under the old id, and asking for it brings no row back.
    let uri = format!("/api/v1/spaces/{}/threads", fx.space_id);
    let body = json!({ "agent_id": "brain", "title": "Notes" });
    let (status, answer) = fx.http("POST", &uri, Some(body)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{answer}");
    let (polvo, brain) = ("polvo".into(), "brain".into());
    let refused = check_targets(&fx.storage, &fx.space_dir, &fx.space_id, &polvo, &[&brain]);
    assert_eq!(refused.unwrap_err().to_string(), "missing agent `brain`");
    assert!(!fx.has_row("brain"));
}

#[tokio::test]
async fn the_main_agent_stays_the_main_agent() {
    let fx = Fixture::new(0);
    let saved = fx.save("polvo", named("Nexo")).await;
    assert_eq!(saved, pair("nexo", "Nexo"));
    let uri = format!("/api/v1/spaces/{}", fx.space_id);
    let (_, space) = fx.http("GET", &uri, None).await;
    assert_eq!(space["main_agent_id"], "nexo");
    assert_eq!(space["repairs"], json!([]));
    let record = fx.storage.get_space(&fx.space_id).unwrap().unwrap();
    assert_eq!(record.main_agent_id, AgentId::from("nexo"));
    assert_eq!(fx.agent_of(&fx.thread_id), AgentId::from("nexo"));
}

#[tokio::test]
async fn a_name_that_is_taken_gets_a_number() {
    let fx = Fixture::new(0);
    fx.add_agent("nexo", "Nexo");
    fx.add_agent("brain", "Brain");
    let saved = fx.save("brain", named("Nexo")).await;
    assert_eq!(saved, pair("nexo-2", "Nexo 2"));
    // Saving what the page shows changes nothing.
    assert_eq!(fx.save("nexo-2", named("Nexo 2")).await, saved);

    // A deleted agent keeps its chats, so a new one does not get its id.
    let uri = format!("/api/v1/spaces/{}/agents", fx.space_id);
    let (status, _) = fx.http("DELETE", &format!("{uri}/nexo"), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, made) = fx.http("POST", &uri, Some(named("Nexo"))).await;
    assert_eq!(status, StatusCode::OK, "{made}");
    assert_eq!(
        (&made["id"], &made["name"]),
        (&json!("nexo-3"), &json!("Nexo 3"))
    );

    let (status, refused) = fx.patch("nexo-2", named("Owner")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(fx.folders(), ["nexo-2", "nexo-3", "polvo"]);
}

#[tokio::test]
async fn a_save_without_a_new_name_never_changes_the_name() {
    let fx = Fixture::new(0);
    let role = |name: &str, role: &str| json!({ "name": name, "role": role });
    // Agents of an older version, whose folders did not follow their names.
    let call = |id: &str, name: &str| {
        let path = format!("agents/{id}/agent.yaml");
        let yaml = fx
            .read(&path)
            .replace("name: Agent", &format!("name: {name}"));
        fx.write(&path, &yaml);
    };
    fx.add_agent("ada", "Ada");
    fx.add_agent("ada-2", "Agent");
    fx.add_agent("brain", "Agent");
    fx.add_agent("boss", "Agent");
    call("ada-2", "Ada");
    call("brain", "Nexo");
    call("boss", "Owner");

    let saved = fx.save("ada-2", role("Ada", "Planner")).await;
    assert_eq!(saved, pair("ada-2", "Ada"));
    assert_eq!(fx.yaml("agents/ada-2/agent.yaml")["role"], "Planner");
    let saved = fx.save("ada-2", json!({ "role": "Critic" })).await;
    assert_eq!(saved, pair("ada-2", "Ada"));
    let saved = fx.save("boss", role("Owner", "Planner")).await;
    assert_eq!(saved, pair("boss", "Owner"));
    // Nobody has this id, so the folder follows.
    let saved = fx.save("brain", role("Nexo", "Planner")).await;
    assert_eq!(saved, pair("nexo", "Nexo"));
    assert_eq!(fx.folders(), ["ada", "ada-2", "boss", "nexo", "polvo"]);
}

#[tokio::test]
async fn an_agent_that_is_busy_keeps_its_name_and_takes_other_settings() {
    let fx = Fixture::new(0);
    fx.add_agent("brain", "Brain");
    let chat = fx.chat("brain");
    let queued = (fx.storage)
        .enqueue_send(&fx.space_id, "owner", &"r1".into(), &chat, "Go", "hash")
        .unwrap();
    let before = fx.read("agents/brain/agent.yaml");
    let refused = async |why: &str| {
        let body = json!({ "name": "Nexo", "role": "Planner", "soul": "New" });
        let (status, answer) = fx.patch("brain", body).await;
        assert_eq!(status, StatusCode::CONFLICT, "{answer}");
        assert_eq!(answer["error"]["code"], "agent_busy");
        assert_eq!(answer["error"]["message"], why);
        assert_eq!(fx.read("agents/brain/agent.yaml"), before);
        assert_ne!(fx.read("agents/brain/SOUL.md"), "New");
        assert_eq!(fx.agent_of(&chat), AgentId::from("brain"));
        assert!(!fx.has_row("nexo"));
    };
    refused("Brain is working. Rename it when it is done.").await;
    let (run, done) = (&queued.ack.run_id, RunOutcome::Succeeded);
    fx.storage
        .record_run_finished(&fx.space_id, &chat, run, done, None)
        .unwrap();
    fx.propose("brain");
    refused("Brain has a change that waits for your answer. Answer it, then rename.").await;

    // The name of an agent from an older version, whose folder did not follow.
    fx.write(
        "agents/brain/agent.yaml",
        &before.replace("name: Brain", "name: Nexo"),
    );
    let role = json!({ "name": "Nexo", "role": "Planner" });
    assert_eq!(fx.save("brain", role.clone()).await, pair("brain", "Nexo"));
    assert_eq!(fx.yaml("agents/brain/agent.yaml")["role"], "Planner");
    let answered = "UPDATE proposals SET state = 'applied'";
    fx.database().execute(answered, []).unwrap();
    assert_eq!(fx.save("brain", role).await, pair("nexo", "Nexo"));
    assert_eq!(fx.agent_of(&chat), AgentId::from("nexo"));
}

#[tokio::test]
async fn a_space_opens_when_its_agents_get_no_rows() {
    let fx = Fixture::new(0);
    fx.add_agent("ada", "Ada");
    let full = "CREATE TRIGGER full BEFORE UPDATE ON agents \
                BEGIN SELECT RAISE(ABORT, 'the disk is full'); END";
    fx.database().execute_batch(full).unwrap();
    let uri = format!("/api/v1/spaces/{}", fx.space_id);
    let (status, space) = fx.http("GET", &uri, None).await;
    assert_eq!(status, StatusCode::OK, "{space}");
    assert_eq!(space["agents"].as_array().unwrap().len(), 2);
}

/// What a crash leaves between the move of the folder and the commit of the rows.
#[tokio::test]
async fn the_next_save_finishes_a_rename_that_was_cut_short() {
    let fx = Fixture::new(0);
    fx.add_agent("brain", "Brain");
    fx.write("tasks/plan/plan.md", "---\nassignee: brain\n---\n# Plan\n");
    let chat = fx.chat("brain");
    let agents = fx.space_dir.join("agents");
    std::fs::rename(agents.join("brain"), agents.join("nexo")).unwrap();

    assert_eq!(fx.save("nexo", named("Nexo")).await, pair("nexo", "Nexo"));
    assert_eq!(fx.agent_of(&chat), AgentId::from("nexo"));
    assert!(!fx.has_row("brain"));
    assert_eq!(fx.yaml("agents/nexo/agent.yaml")["id"], "nexo");
    let polvo = fx.yaml("agents/polvo/agent.yaml")["delegates"].clone();
    assert_eq!(
        polvo,
        serde_yaml::from_str::<serde_yaml::Value>("[nexo]").unwrap()
    );
    let task = fx.read("tasks/plan/plan.md");
    assert_eq!(task, "---\nassignee: nexo\n---\n# Plan\n");
}

const TASK: &str = "---\nassignee: brain\n---\n# Plan\n";
const WORKFLOW: &str =
    "steps:\n  - id: plan\n    type: agent_turn\n    with: { agent: brain, task: Plan. }\n";

/// The files that name `brain`. A rename writes those of the agents first, then the workflows, then
/// the tasks.
const NAMING_BRAIN: [&str; 4] = [
    "agents/ada/agent.yaml",
    "agents/polvo/agent.yaml",
    "workflows/plan.yaml",
    "tasks/plan/plan.md",
];

impl Fixture {
    /// An agent with a chat, named by two teammates, a workflow and a task, all committed.
    async fn with_brain() -> (Self, ThreadId) {
        let fx = Self::new(0);
        fx.add_agent("brain", "Brain");
        fx.add_agent("ada", "Ada");
        fx.save("ada", json!({ "delegates": ["brain"] })).await;
        fx.write("workflows/plan.yaml", WORKFLOW);
        fx.write("tasks/plan/plan.md", TASK);
        checkpoint_space(&fx.space_dir, "user", "Before", None).unwrap();
        let chat = fx.chat("brain");
        (fx, chat)
    }

    fn move_folder(&self, from: &str, to: &str) {
        let agents = self.space_dir.join("agents");
        std::fs::rename(agents.join(from), agents.join(to)).unwrap();
    }

    fn edit(&self, path: &str, from: &str, to: &str) {
        let text = self.read(path);
        assert!(text.contains(from), "{path}: {text}");
        self.write(path, &text.replace(from, to));
    }

    async fn open(&self) -> Value {
        let uri = format!("/api/v1/spaces/{}", self.space_id);
        let (status, space) = self.http("GET", &uri, None).await;
        assert_eq!(status, StatusCode::OK, "{space}");
        space
    }

    fn git(&self, args: &[&str]) -> String {
        git_run(&self.space_dir, args).unwrap()
    }

    /// Opens the space, and all that named `brain` names `nexo`.
    async fn opens_as_nexo(&self, chat: &ThreadId, cut: &str) {
        let space = self.open().await;
        let list = |key: &str| space[key].as_array().unwrap().clone();
        let nexo = list("agents").into_iter().find(|a| a["id"] == "nexo");
        assert_eq!(nexo.expect(cut)["name"], "Nexo", "{cut}");
        let shown = list("threads").into_iter().find(|t| t["id"] == json!(chat));
        assert_eq!(shown.expect(cut)["agent_id"], "nexo", "{cut}");
        assert_eq!(space["diagnostics"], json!([]), "{cut}");
        assert!(!self.has_row("brain"), "{cut}");
        assert_eq!(self.yaml("agents/nexo/agent.yaml")["id"], "nexo", "{cut}");
        for path in NAMING_BRAIN {
            let text = self.read(path);
            assert!(text.contains("nexo"), "{cut}, {path}: {text}");
            assert!(!text.contains("brain"), "{cut}, {path}: {text}");
        }
        let left = self.git(&["status", "--porcelain", "agents/brain", "agents/nexo"]);
        assert_eq!(left, "", "{cut}");
        // The next time there is nothing to do.
        let head = self.git(&["rev-parse", "HEAD"]);
        self.open().await;
        assert_eq!(self.git(&["rev-parse", "HEAD"]), head, "{cut}");
    }
}

#[tokio::test]
async fn an_opened_space_finishes_a_rename_cut_short_after_the_folder_moved() {
    let (fx, chat) = Fixture::with_brain().await;
    fx.edit("agents/brain/agent.yaml", "name: Brain", "name: Nexo");
    fx.move_folder("brain", "nexo");
    fx.opens_as_nexo(&chat, "after the move").await;
}

#[tokio::test]
async fn an_opened_space_finishes_a_rename_cut_short_after_the_commit() {
    for written in 0..=NAMING_BRAIN.len() {
        let (fx, chat) = Fixture::with_brain().await;
        let before = NAMING_BRAIN.map(|path| fx.read(path));
        fx.save("brain", named("Nexo")).await;
        // The files that the rename had not written yet, and `agent.yaml`, which is the last one.
        for (path, text) in NAMING_BRAIN.iter().zip(&before).skip(written) {
            fx.write(path, text);
        }
        fx.edit("agents/nexo/agent.yaml", "id: nexo", "id: brain");
        fx.opens_as_nexo(&chat, &format!("after {written} files"))
            .await;
    }
}

#[tokio::test]
async fn an_opened_space_finishes_a_rename_of_the_main_agent() {
    let fx = Fixture::new(0);
    fx.edit("agents/polvo/agent.yaml", "name: Polvo", "name: Nexo");
    fx.move_folder("polvo", "nexo");
    let space = fx.open().await;
    assert_eq!(space["main_agent_id"], "nexo");
    assert_eq!(fx.yaml("space.yaml")["main_agent"], "nexo");
    assert_eq!(fx.agent_of(&fx.thread_id), AgentId::from("nexo"));
}

#[tokio::test]
async fn an_opened_space_starts_no_rename() {
    // An agent of an older version, whose folder did not follow its name.
    let (fx, chat) = Fixture::with_brain().await;
    fx.edit("agents/brain/agent.yaml", "name: Brain", "name: Nexo");
    // A folder that somebody moved, and a copy with the name of its folder.
    fx.add_agent("vero", "Vero");
    fx.move_folder("vero", "inter");
    let copy = fx.read("agents/ada/agent.yaml");
    fx.write(
        "agents/lia/agent.yaml",
        &copy.replace("name: Ada", "name: Lia"),
    );
    let state = || (fx.git(&["status", "--porcelain"]), fx.git(&["diff"]));
    let before = state();
    fx.open().await;
    assert_eq!(state(), before);
    assert_eq!(fx.folders(), ["ada", "brain", "inter", "lia", "polvo"]);
    assert_eq!(fx.agent_of(&chat), AgentId::from("brain"));
    assert!(fx.has_row("vero"));
    assert!(fx.has_row("ada"));
}

#[tokio::test]
async fn a_rename_that_fails_leaves_the_agent_as_it_was() {
    let (fx, chat) = Fixture::with_brain().await;
    let before = fx.read("agents/brain/agent.yaml");
    // The commit fails, after the folder moved.
    let full = "CREATE TABLE no_rows (id INTEGER PRIMARY KEY);
                CREATE TABLE late (id INTEGER REFERENCES no_rows (id) DEFERRABLE INITIALLY DEFERRED);
                CREATE TRIGGER full AFTER DELETE ON agents BEGIN INSERT INTO late VALUES (1); END";
    fx.database().execute_batch(full).unwrap();
    let (status, answer) = fx.patch("brain", named("Nexo")).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{answer}");
    assert_eq!(fx.folders(), ["ada", "brain", "polvo"]);
    assert_eq!(fx.read("agents/brain/agent.yaml"), before);
    assert_eq!(fx.agent_of(&chat), AgentId::from("brain"));
}

#[cfg(unix)]
#[tokio::test]
async fn a_task_that_cannot_be_written_does_not_keep_an_agent_from_its_settings() {
    use std::os::unix::fs::PermissionsExt;

    let (fx, chat) = Fixture::with_brain().await;
    let task = fx.space_dir.join("tasks/plan");
    let allow = |mode| std::fs::set_permissions(&task, PermissionsExt::from_mode(mode)).unwrap();
    allow(0o555);
    let body = json!({ "name": "Nexo", "role": "Planner", "soul": "New" });
    assert_eq!(fx.save("brain", body).await, pair("nexo", "Nexo"));
    assert_eq!(fx.read("agents/nexo/SOUL.md"), "New");
    assert_eq!(fx.agent_of(&chat), AgentId::from("nexo"));
    fx.save("nexo", json!({ "role": "Critic" })).await;
    assert_eq!(fx.yaml("agents/nexo/agent.yaml")["role"], "Critic");
    assert_eq!(fx.read("tasks/plan/plan.md"), TASK);
    // What could be written is committed all the same.
    let unsaved = fx.git(&["status", "--porcelain", "--", "agents", "workflows"]);
    assert_eq!(unsaved.trim(), "");

    allow(0o755);
    fx.opens_as_nexo(&chat, "after the task can be written")
        .await;
    assert_eq!(fx.yaml("agents/nexo/agent.yaml")["role"], "Critic");
}

/// Two failures: a rename was cut after the folder moved, and then a file cannot be written.
#[cfg(unix)]
#[tokio::test]
async fn a_commit_that_names_the_new_id_has_the_folder_under_it() {
    use std::os::unix::fs::PermissionsExt;

    let (fx, _) = Fixture::with_brain().await;
    fx.edit("agents/brain/agent.yaml", "name: Brain", "name: Nexo");
    fx.move_folder("brain", "nexo");
    let task = fx.space_dir.join("tasks/plan");
    let allow = |mode| std::fs::set_permissions(&task, PermissionsExt::from_mode(mode)).unwrap();
    allow(0o555);
    fx.open().await;
    allow(0o755);

    let polvo = fx.git(&["show", "HEAD:agents/polvo/agent.yaml"]);
    assert!(polvo.contains("nexo"), "{polvo}");
    let folders = fx.git(&["ls-tree", "--name-only", "HEAD", "agents/"]);
    assert_eq!(folders, "agents/ada\nagents/nexo\nagents/polvo\n");
}

#[tokio::test]
async fn an_accented_letter_counts_in_the_id_of_a_new_name_only() {
    let fx = Fixture::new(0);
    // Made before accents counted, and one whose name then gave no id.
    fx.add_agent("jos", "José");
    fx.add_agent("item-1", "É");
    for (id, name) in [("jos", "José"), ("item-1", "É")] {
        let role = json!({ "role": "Planner" });
        assert_eq!(fx.save(id, role).await, pair(id, name));
    }

    fx.add_agent("ada", "Ada");
    let body = named("João Leão");
    assert_eq!(fx.save("ada", body).await, pair("joao-leao", "João Leão"));
}

#[tokio::test]
async fn an_agent_made_before_accents_counted_does_not_share_its_name() {
    let fx = Fixture::new(0);
    // Its id left the letter out.
    fx.add_agent("jos", "José");
    let uri = format!("/api/v1/spaces/{}/agents", fx.space_id);
    let (status, made) = fx.http("POST", &uri, Some(named("José"))).await;
    assert_eq!(status, StatusCode::OK, "{made}");
    assert_eq!(
        (&made["id"], &made["name"]),
        (&json!("jose-2"), &json!("José 2"))
    );
    fx.add_agent("ada", "Ada");
    let saved = fx.save("ada", named("josé")).await;
    assert_eq!(saved, pair("jose-3", "josé 3"));
}

#[tokio::test]
async fn letters_of_more_languages_count_in_an_id() {
    let fx = Fixture::new(0);
    let uri = format!("/api/v1/spaces/{}/agents", fx.space_id);
    for (name, id) in [
        ("Şebnem Ağrı", "sebnem-agri"),
        ("Đuro Řehoř Țiț", "duro-rehor-tit"),
        ("Ænne Groß", "aenne-gross"),
    ] {
        let (status, made) = fx.http("POST", &uri, Some(named(name))).await;
        assert_eq!(status, StatusCode::OK, "{made}");
        assert_eq!(made["id"], id);
    }
}

#[tokio::test]
async fn a_copy_of_a_deleted_agent_does_not_take_its_chats() {
    // An older version wrote the space in front of the id.
    for in_space in [false, true] {
        let (fx, chat) = Fixture::with_brain().await;
        let mut yaml = fx.read("agents/brain/agent.yaml");
        if in_space {
            yaml = yaml.replace("id: brain", &format!("id: {}:brain", fx.space_id));
        }
        fx.write(
            "agents/nexo/agent.yaml",
            &yaml.replace("name: Brain", "name: Nexo"),
        );

        let uri = format!("/api/v1/spaces/{}/agents/brain", fx.space_id);
        let (status, answer) = fx.http("DELETE", &uri, None).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        fx.open().await;
        assert_eq!(fx.agent_of(&chat), AgentId::from("brain"), "{in_space}");
        assert_eq!(fx.yaml("agents/nexo/agent.yaml")["id"], "nexo");
        assert_eq!(fx.read("tasks/plan/plan.md"), TASK);
    }
}

#[tokio::test]
async fn a_copy_of_a_folder_is_another_agent() {
    let fx = Fixture::new(0);
    fx.add_agent("brain", "Brain");
    fx.write("tasks/plan/plan.md", "---\nassignee: brain\n---\n# Plan\n");
    let chat = fx.chat("brain");
    let yaml = fx.read("agents/brain/agent.yaml");
    fx.write("agents/nexo/agent.yaml", &yaml);

    assert_eq!(fx.save("nexo", named("Nexo")).await, pair("nexo", "Nexo"));
    assert_eq!(fx.agent_of(&chat), AgentId::from("brain"));
    assert!(fx.has_row("brain"));
    assert_eq!(fx.read("agents/brain/agent.yaml"), yaml);
    assert!(fx.read("tasks/plan/plan.md").contains("assignee: brain"));
}

#[tokio::test]
async fn an_agent_of_another_space_follows_under_a_name_that_is_free_there() {
    let fx = Fixture::new(0);
    let root = fx.tmp.path().join("two");
    let body = json!({ "root_path": root, "name": "Two" });
    let (status, two) = fx.http("POST", "/api/v1/spaces", Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{two}");
    let two = two["id"].as_str().unwrap().into();
    add_agent(&fx.storage, &root, &two, "nexo", "Nexo");
    fx.add_agent("brain", "Brain");
    let share = json!({ "space_ids": [fx.space_id, two] });
    fx.save("brain", share).await;
    let in_two = |agent: &str| {
        let text = std::fs::read_to_string(root.join("agents").join(agent).join("agent.yaml"));
        serde_yaml::from_str::<serde_yaml::Value>(&text.unwrap()).unwrap()
    };

    assert_eq!(fx.save("brain", named("Nexo")).await, pair("nexo", "Nexo"));
    assert_eq!(in_two("nexo-2")["name"], "Nexo 2");
    // The number is no change of its own, and it does not come back.
    let role = json!({ "role": "Planner" });
    assert_eq!(fx.save("nexo", role).await, pair("nexo", "Nexo"));
    assert_eq!(in_two("nexo-2")["role"], "Planner");
    // Nor when the name is free there again.
    std::fs::remove_dir_all(root.join("agents/nexo")).unwrap();
    let forgotten = "DELETE FROM agents WHERE space_id = ?1 AND id IN ('nexo', ?1 || ':nexo')";
    fx.database().execute(forgotten, [two.as_str()]).unwrap();
    let role = json!({ "role": "Writer" });
    assert_eq!(fx.save("nexo", role).await, pair("nexo", "Nexo"));
    assert_eq!(in_two("nexo-2")["name"], "Nexo 2");
    assert_eq!(in_two("nexo-2")["role"], "Writer");
    let uri = format!("/api/v1/spaces/{two}/agents/nexo-2");
    let role = json!({ "role": "Critic" });
    let (status, saved) = fx.http("PATCH", &uri, Some(role)).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let here = fx.yaml("agents/nexo/agent.yaml");
    assert_eq!(here["name"], "Nexo");
    assert_eq!(here["role"], "Critic");

    // The copy is at work: this space is saved, and the answer says what waits.
    let chat = (fx.storage)
        .create_thread(&two, &"nexo-2".into(), "Plans")
        .unwrap();
    fx.storage
        .enqueue_send(&two, "owner", &"r1".into(), &chat.id, "Go", "hash")
        .unwrap();
    let (status, answer) = fx.patch("nexo", named("Vero")).await;
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    assert_eq!(answer["error"]["code"], "agent_busy");
    let why = "Saved here. Two is not updated: it is working there. Save again later.";
    assert_eq!(answer["error"]["message"], why);
    assert_eq!(fx.folders(), ["polvo", "vero"]);
    assert_eq!(in_two("nexo-2")["name"], "Nexo 2");
}
