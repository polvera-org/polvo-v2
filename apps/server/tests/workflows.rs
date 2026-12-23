mod support;

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use http::StatusCode;
use polvo::delegation::MAX_ACTIVE_TEAMMATE_TURNS;
use polvo::runtime::tools::{ScopedToolExtras, ScopedToolOutcome, execute_scoped_tool_with};
use polvo::runtime::{Runtime, RuntimeEvent, ScriptedRuntime, TurnRequest};
use polvo::storage::Storage;
use polvo::turns::Turns;
use polvo::types::{MessageRecord, MessageRole, RunId, RunOutcome, RunState, ThreadId};
use polvo::workflows::{self, TURN_HOOKS};
use sandcrab_workflow::Engine;
use serde_json::{Value, json};
use support::{Fixture, wait_until};
use tokio::sync::mpsc::Sender;

const SOON: Duration = Duration::from_secs(5);

/// The turns of some teammates fail or never end; every other turn is the scripted agent's.
struct Team {
    scripted: ScriptedRuntime,
    failing: HashSet<&'static str>,
    /// An agent whose first turn fails and whose later turns work.
    failing_once: Mutex<HashSet<&'static str>>,
}

impl Team {
    fn new(delay_ms: u64) -> Self {
        Self {
            scripted: ScriptedRuntime::new(delay_ms),
            failing: HashSet::new(),
            failing_once: Mutex::default(),
        }
    }
}

#[async_trait::async_trait]
impl Runtime for Team {
    async fn run_turn(&self, req: TurnRequest, sink: Sender<RuntimeEvent>) {
        let agent = req.agent_id.as_str();
        let fails = self.failing.contains(agent) || self.failing_once.lock().unwrap().remove(agent);
        if !fails {
            return self.scripted.run_turn(req, sink).await;
        }
        let _ = sink.send(RuntimeEvent::RunStarted).await;
        let failed = RuntimeEvent::RunFinished {
            outcome: RunOutcome::Failed,
            error: Some(polvo::types::RunError {
                code: "no_account".to_string(),
                message: "No account can run this model".to_string(),
            }),
        };
        let _ = sink.send(failed).await;
    }

    async fn cancel(&self, run_id: &RunId) {
        self.scripted.cancel(run_id).await;
    }
}

fn step(id: &str, agent: &str, task: &str, depends_on: &[&str]) -> Value {
    json!({ "id": id, "type": "agent_turn", "depends_on": depends_on, "with": { "agent": agent, "task": task } })
}

impl Fixture {
    /// A turn of the owner in the main chat that has ended: the chat is free for the end of a run.
    fn ended_turn(&self) -> RunId {
        let run_id = self.queue_turn(&self.thread_id);
        self.end_turn(&run_id);
        run_id
    }

    /// A turn of the main chat that goes on: the chat is busy.
    fn queue_turn(&self, thread_id: &ThreadId) -> RunId {
        let request = format!("req_{}", uuid::Uuid::new_v4().simple()).into();
        let sent =
            self.storage
                .enqueue_send(&self.space_id, "owner", &request, thread_id, "Go", "hash");
        sent.unwrap().ack.run_id
    }

    fn end_turn(&self, run_id: &RunId) {
        let ended = RunOutcome::Succeeded;
        self.storage
            .record_run_finished(&self.space_id, &self.thread_id, run_id, ended, None)
            .unwrap();
    }

    /// Calls a tool as an agent does in a turn of a chat.
    fn call(
        &self,
        turns: &Turns,
        caller: &str,
        chat: &ThreadId,
        tool: &str,
        input: Value,
    ) -> ScopedToolOutcome {
        execute_scoped_tool_with(
            &self.space_id,
            &self.space_dir,
            &caller.into(),
            &self.services.wiki_index,
            tool,
            &input,
            ScopedToolExtras {
                storage: Some(&self.storage),
                thread_id: Some(chat),
                run_id: Some(&"run".into()),
                delegate: Some(&turns.delegate()),
                start_workflow: Some(&turns.start_workflow()),
            },
        )
    }

    /// The main agent starts a workflow from the main chat. Returns the id of the run.
    fn run_workflow(&self, input: Value) -> String {
        let outcome = self.call(&self.turns, "polvo", &self.thread_id, "run_workflow", input);
        assert!(!outcome.is_error, "{:?}", outcome.output);
        outcome.output["run_id"].as_str().unwrap().to_string()
    }

    fn refused(&self, caller: &str, chat: &ThreadId, input: Value) -> String {
        let outcome = self.call(&self.turns, caller, chat, "run_workflow", input);
        assert!(outcome.is_error, "{:?}", outcome.output);
        outcome.output["message"].as_str().unwrap().to_string()
    }

    /// The runs of the main chat as the app reads them.
    async fn runs(&self) -> Vec<Value> {
        let uri = format!(
            "/api/v1/spaces/{}/workflows/runs?origin_thread_id={}",
            self.space_id, self.thread_id
        );
        let (status, body) = self.http("GET", &uri, None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["runs"].as_array().unwrap().clone()
    }

    /// The states of the steps of the first run, in the order of the workflow.
    async fn states(&self) -> Vec<String> {
        let runs = self.runs().await;
        let steps = runs[0]["steps"].as_array().unwrap();
        steps
            .iter()
            .map(|s| s["state"].as_str().unwrap().to_string())
            .collect()
    }

    async fn until_states(&self, wanted: &[&str]) {
        for _ in 0..250 {
            if self.states().await == wanted {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the steps are {:?}, not {wanted:?}", self.states().await);
    }

    async fn post(&self, path: &str) -> (StatusCode, Value) {
        let uri = format!("/api/v1/spaces/{}/workflows/runs/{path}", self.space_id);
        self.http("POST", &uri, None).await
    }

    fn messages(&self, thread_id: &ThreadId) -> Vec<MessageRecord> {
        let chat = self.storage.get_thread_snapshot(&self.space_id, thread_id);
        chat.unwrap().messages
    }

    /// What the main chat was told about its runs.
    fn ends(&self) -> Vec<MessageRecord> {
        let mut messages = self.messages(&self.thread_id);
        messages.retain(|m| m.role == MessageRole::Teammate);
        messages
    }

    /// The main agent's replies. The scripted agent repeats the prompt it got.
    fn replies(&self) -> Vec<String> {
        let mut messages = self.messages(&self.thread_id);
        messages.retain(|m| m.role == MessageRole::Assistant && m.status == "completed");
        messages.into_iter().map(|m| m.text).collect()
    }

    /// The chat of a step of the first run, once the step has started its turn.
    async fn chat_of(&self, step: usize) -> ThreadId {
        for _ in 0..250 {
            if let Some(chat) = self.runs().await[0]["steps"][step]["thread_id"].as_str() {
                return chat.into();
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("step {step} has no chat");
    }

    /// The same database after a stop of the server, as `main` opens it: the runs of the last
    /// process are ended, then the engine takes up its own. The engine lives as long as what
    /// this returns.
    async fn restarted(&self, runtime: Arc<dyn Runtime>) -> (Turns, Arc<Engine>) {
        let file = self.services.data_dir.join("polvo.sqlite3");
        let storage = Storage::open(&file).unwrap();
        storage.mark_interrupted_on_startup().unwrap();
        let turns = Turns::new(storage, runtime, TURN_HOOKS, self.services.data_dir.clone());
        let engine = workflows::open(&turns, &self.services.data_dir).unwrap();
        workflows::resume(&turns).await.unwrap();
        (turns, engine)
    }
}

#[tokio::test]
async fn the_second_step_reads_what_the_first_said_and_the_chat_is_told_once() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    fx.add_agent("vero", "Vero");
    let turn = fx.ended_turn();
    let workflow = json!({ "name": "pair", "steps": [
        step("build", "ada", "Build the thing.\nWith care.", &[]),
        step("review", "vero", "Review the thing.", &["build"]),
    ] });
    let run_id = fx.run_workflow(json!({ "workflow": workflow, "input": "PR 12" }));

    fx.until_states(&["done", "done"]).await;
    let run = &fx.runs().await[0];
    assert_eq!(run["id"], run_id.as_str());
    assert_eq!(
        (&run["name"], &run["state"]),
        (&json!("pair"), &json!("done"))
    );
    // The turn in which the tool was called places the card.
    assert_eq!(run["parent_run_id"], turn.as_str());
    assert_eq!(run["stopping"], false);
    let build = &run["steps"][0];
    assert_eq!(build["agent_id"], "ada");
    assert_eq!(build["title"], "Build the thing.");
    assert_eq!(run["steps"][1]["depends_on"], json!(["build"]));

    // The first teammate got its task and the input, from the chat that started the run.
    let built = fx.messages(&fx.chat_of(0).await);
    assert_eq!(built[0].role, MessageRole::Teammate);
    assert_eq!(built[0].from_thread_id.as_ref(), Some(&fx.thread_id));
    assert!(
        built[0]
            .text
            .starts_with("Build the thing.\nWith care.\n\nInput:\nPR 12\n"),
        "{}",
        built[0].text
    );
    // The second got what the first said.
    let reviewed = fx.messages(&fx.chat_of(1).await);
    let said = &built.last().unwrap().text;
    assert!(said.starts_with("Acknowledged: Build the thing."), "{said}");
    let task = &reviewed[0].text;
    assert!(
        task.starts_with(
            "Review the thing.\n\nInput:\nPR 12\n\nResult of build:\nAcknowledged: Build the thing."
        ),
        "{task}"
    );

    // No step result came one by one: the chat got one message, for the whole run.
    wait_until(SOON, || fx.replies().len() == 1).await;
    let ends = fx.ends();
    assert_eq!(ends.len(), 1, "{ends:?}");
    assert_eq!(ends[0].step_outcome, Some(RunOutcome::Succeeded));
    assert_eq!(ends[0].from_thread_id, None);
    let text = &ends[0].text;
    assert!(text.starts_with("Workflow pair: done\n\n- build: done\n- review: done\n\nResult of review:\nAcknowledged: Review the thing."), "{text}");
    assert!(
        fx.replies()[0]
            .starts_with("Acknowledged: A workflow you started has ended.\n\nWorkflow pair: done")
    );

    // A restart tells it no second time, and starts no step again.
    let (turns, _engine) = fx.restarted(Arc::new(ScriptedRuntime::new(20))).await;
    workflows::deliver_ends(&turns, None);
    assert_eq!(fx.ends().len(), 1);
    assert_eq!(fx.storage.list_threads(&fx.space_id).unwrap().len(), 3);
}

#[tokio::test]
async fn a_condition_that_is_false_skips_the_steps_behind_it() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    let workflow = json!({ "steps": [
        step("review", "ada", "Review it.", &[]),
        { "id": "changes-wanted", "type": "condition", "depends_on": ["review"],
          "with": { "step": "review", "contains": "VERDICT: CHANGES" } },
        step("fix", "ada", "Fix it.", &["changes-wanted", "review"]),
    ] });
    fx.run_workflow(json!({ "workflow": workflow }));

    fx.until_states(&["done", "skipped", "skipped"]).await;
    assert_eq!(fx.runs().await[0]["state"], "done");
    wait_until(SOON, || fx.ends().len() == 1).await;
    let text = &fx.ends()[0].text;
    assert!(text.starts_with("Workflow: done\n\n- review: done\n- changes-wanted: skipped\n- fix: skipped\n\nResult of review:\n"), "{text}");
    // Only the review had a turn.
    assert_eq!(fx.storage.list_threads(&fx.space_id).unwrap().len(), 2);
    assert!(fx.runs().await[0]["steps"][2].get("thread_id").is_none());
}

#[tokio::test]
async fn a_turn_that_fails_fails_its_step_and_a_retry_by_hand_takes_the_run_up() {
    let mut team = Team::new(20);
    team.failing_once = Mutex::new(HashSet::from(["vero"]));
    let fx = Fixture::with_runtime(Arc::new(team));
    fx.add_agent("ada", "Ada");
    fx.add_agent("vero", "Vero");
    fx.ended_turn();
    let workflow = json!({ "name": "pair", "steps": [
        step("build", "ada", "Build it.", &[]),
        step("review", "vero", "Review it.", &["build"]),
    ] });
    let run_id = fx.run_workflow(json!({ "workflow": workflow }));

    fx.until_states(&["done", "failed"]).await;
    assert_eq!(fx.runs().await[0]["state"], "failed");
    wait_until(SOON, || fx.replies().len() == 1).await;
    let end = &fx.ends()[0];
    assert_eq!(end.step_outcome, Some(RunOutcome::Failed));
    assert!(
        end.text.starts_with(
            "Workflow pair: failed\n\n- build: done\n- review: failed\n\nResult of build:\n"
        ),
        "{}",
        end.text
    );
    assert!(
        end.text
            .ends_with("review failed:\nfailed: Error (no_account): No account can run this model"),
        "{}",
        end.text
    );
    let failed_chat = fx.chat_of(1).await;

    // A step that is done is not tried again.
    let (status, body) = fx.post(&format!("{run_id}/steps/build/retry")).await;
    assert_eq!(
        (status, &body["error"]["code"]),
        (StatusCode::CONFLICT, &json!("workflow_step_not_retryable"))
    );

    let (status, body) = fx.post(&format!("{run_id}/steps/review/retry")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    fx.until_states(&["done", "done"]).await;
    // The new try has its own chat, and the end of the run is told again.
    assert_ne!(fx.chat_of(1).await, failed_chat);
    wait_until(SOON, || fx.ends().len() == 2).await;
    assert_eq!(fx.ends()[1].step_outcome, Some(RunOutcome::Succeeded));
}

#[tokio::test]
async fn retry_in_the_file_tries_a_failed_turn_again_without_anyone() {
    let mut team = Team::new(20);
    team.failing_once = Mutex::new(HashSet::from(["ada"]));
    let fx = Fixture::with_runtime(Arc::new(team));
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    let mut build = step("build", "ada", "Build it.", &[]);
    build["retry"] = json!(1);
    fx.run_workflow(json!({ "workflow": { "steps": [build] } }));

    fx.until_states(&["done"]).await;
    // One chat for each try.
    assert_eq!(fx.storage.list_threads(&fx.space_id).unwrap().len(), 3);
    wait_until(SOON, || fx.ends().len() == 1).await;
    assert_eq!(fx.ends()[0].step_outcome, Some(RunOutcome::Succeeded));
}

#[tokio::test]
async fn stop_ends_the_running_turn_and_a_retry_goes_on_to_the_end() {
    let team = Arc::new(Team::new(60_000));
    let fx = Fixture::with_runtime(team.clone());
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    let workflow = json!({ "steps": [
        step("build", "ada", "Build it.", &[]),
        step("review", "ada", "Review it.", &["build"]),
    ] });
    let run_id = fx.run_workflow(json!({ "workflow": workflow }));
    fx.until_states(&["running", "waiting"]).await;
    let chat = fx.chat_of(0).await;
    let state_of = |chat: &ThreadId| {
        let chat = fx.storage.get_thread_snapshot(&fx.space_id, chat);
        chat.unwrap().runs[0].status
    };
    wait_until(SOON, || state_of(&chat) == RunState::Running).await;

    let (status, body) = fx.post(&format!("{run_id}/cancel")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["run"]["state"], "cancelled");
    assert_eq!(body["run"]["stopping"], false);
    assert_eq!(fx.states().await, ["cancelled", "waiting"]);
    // The teammate's turn was told to stop, and did.
    wait_until(SOON, || state_of(&chat) == RunState::Cancelled).await;
    wait_until(SOON, || fx.ends().len() == 1).await;
    assert_eq!(fx.ends()[0].step_outcome, Some(RunOutcome::Cancelled));
    assert!(
        fx.ends()[0]
            .text
            .starts_with("Workflow: cancelled\n\n- build: cancelled\n- review: waiting")
    );

    // A second stop finds nothing to stop.
    let (status, body) = fx.post(&format!("{run_id}/cancel")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // A stop of a run that never was, or of another space, is not found.
    let (status, _) = fx.post("nope/cancel").await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, body) = fx.post(&format!("{run_id}/steps/build/retry")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["run"]["state"], "running");
    fx.until_states(&["running", "waiting"]).await;
    assert_ne!(fx.chat_of(0).await, chat);
}

#[tokio::test]
async fn a_turn_that_a_restart_cut_off_fails_its_step_and_the_chat_is_told_once() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    fx.run_workflow(json!({ "workflow": { "name": "solo", "steps": [step("build", "ada", "Build it.", &[])] } }));
    fx.chat_of(0).await;
    let chats = fx.storage.list_threads(&fx.space_id).unwrap().len();

    // The step finds the turn it had started, which the restart ended. It starts no second one.
    let _server = fx.restarted(Arc::new(ScriptedRuntime::new(20))).await;
    fx.until_states(&["failed"]).await;
    assert_eq!(fx.storage.list_threads(&fx.space_id).unwrap().len(), chats);
    wait_until(SOON, || fx.replies().len() == 1).await;
    let end = &fx.ends()[0];
    assert_eq!(end.step_outcome, Some(RunOutcome::Failed));
    assert!(end.text.ends_with("build failed:\ninterrupted: Error (server_restarted): Server restarted while run was active"), "{}", end.text);

    // A second restart tells nothing again.
    let _server = fx.restarted(Arc::new(ScriptedRuntime::new(20))).await;
    assert_eq!(fx.ends().len(), 1);
}

#[tokio::test]
async fn a_step_with_retry_is_tried_again_after_a_restart() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    let mut build = step("build", "ada", "Build it.", &[]);
    build["retry"] = json!(1);
    fx.run_workflow(json!({ "workflow": { "steps": [build] } }));
    fx.until_states(&["running"]).await;
    let cut_off = fx.chat_of(0).await;

    let _server = fx.restarted(Arc::new(ScriptedRuntime::new(20))).await;
    fx.until_states(&["done"]).await;
    assert_ne!(fx.chat_of(0).await, cut_off);
    wait_until(SOON, || fx.ends().len() == 1).await;
    assert_eq!(fx.ends()[0].step_outcome, Some(RunOutcome::Succeeded));
}

#[tokio::test]
async fn a_run_that_ended_while_its_chat_was_busy_is_told_when_the_chat_is_free() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    let busy = fx.queue_turn(&fx.thread_id);
    fx.run_workflow(json!({ "workflow": { "steps": [step("build", "ada", "Build it.", &[])] } }));
    fx.until_states(&["done"]).await;
    assert!(fx.ends().is_empty());
    // The run places its card in the turn that was running when it started.
    assert_eq!(fx.runs().await[0]["parent_run_id"], busy.as_str());

    // After a restart too: the run is still unheard.
    fx.end_turn(&busy);
    let _server = fx.restarted(Arc::new(ScriptedRuntime::new(20))).await;
    wait_until(SOON, || fx.replies().len() == 1).await;
    assert_eq!(fx.ends().len(), 1);
}

#[tokio::test]
async fn only_the_main_agent_starts_a_workflow_and_only_for_its_delegates() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    fx.add_agent("ben", "Ben");
    let main = &fx.thread_id;
    let one = |agent: &str| json!({ "workflow": { "steps": [step("a", agent, "Work", &[])] } });

    let outcome = fx.call(&fx.turns, "ada", main, "run_workflow", one("ben"));
    assert_eq!(outcome.output["error"], "main_agent_required");

    // Every target is checked before anything starts: the first step's agent is fine.
    let uri = format!("/api/v1/spaces/{}/agents/polvo", fx.space_id);
    let only_ada = Some(json!({ "delegates": ["ada"] }));
    assert_eq!(fx.http("PATCH", &uri, only_ada).await.0, StatusCode::OK);
    let two = json!({ "workflow": { "steps": [step("a", "ada", "Work", &[]), step("b", "ben", "Work", &["a"])] } });
    assert_eq!(
        fx.refused("polvo", main, two),
        "agent `polvo` cannot delegate to `ben`"
    );
    assert_eq!(
        fx.refused("polvo", main, one("nobody")),
        "missing agent `nobody`"
    );
    assert_eq!(
        fx.refused("polvo", main, json!({})),
        "give one of `name` and `workflow`"
    );
    assert_eq!(
        fx.refused(
            "polvo",
            main,
            json!({ "name": "x", "workflow": { "steps": [] } })
        ),
        "give one of `name` and `workflow`"
    );
    let bad = json!({ "workflow": { "steps": [{ "id": "a", "type": "agent_turn", "with": { "agent": "ada" } }] } });
    assert_eq!(
        fx.refused("polvo", main, bad),
        "step a: missing field `task`"
    );
    let unknown = json!({ "workflow": { "steps": [{ "id": "a", "type": "send_mail" }] } });
    assert_eq!(
        fx.refused("polvo", main, unknown),
        "step a: no step type named send_mail is registered"
    );
    assert!(fx.runs().await.is_empty());
    assert_eq!(fx.storage.list_threads(&fx.space_id).unwrap().len(), 1);

    // The agent itself is a target it may always name. Its step chat starts no workflow of its own.
    fx.run_workflow(one("polvo"));
    fx.until_states(&["running"]).await;
    let step_chat = fx.chat_of(0).await;
    assert_eq!(
        fx.refused("polvo", &step_chat, one("ada")),
        "a chat that was given a task cannot start a workflow"
    );
    // Nor does it delegate.
    let outcome = fx.call(
        &fx.turns,
        "polvo",
        &step_chat,
        "delegate_task",
        json!({ "agent": "ada", "task": "x" }),
    );
    assert_eq!(
        outcome.output["message"],
        "a chat that was given a task cannot delegate"
    );
}

#[tokio::test]
async fn a_saved_workflow_is_read_from_its_file() {
    let fx = Fixture::new(60_000);
    fx.add_agent("inter", "Inter");
    fx.add_agent("vero", "Vero");
    let main = &fx.thread_id;
    assert_eq!(
        fx.refused("polvo", main, json!({ "name": "build-review" })),
        "there is no file workflows/build-review.yaml"
    );
    assert!(
        fx.refused("polvo", main, json!({ "name": "../space" }))
            .starts_with("a workflow's name has letters")
    );

    let folder = fx.space_dir.join("workflows");
    std::fs::create_dir_all(&folder).unwrap();
    let example = include_str!("../../../docs/workflows/build-review.yaml");
    std::fs::write(folder.join("build-review.yaml"), example).unwrap();
    // The trap of YAML: a plain text with ": " in it. The error says what to do.
    std::fs::write(folder.join("trap.yaml"), "steps:\n  - id: a\n    type: agent_turn\n    with:\n      agent: vero\n      task: End with VERDICT: APPROVE\n").unwrap();
    let trap = fx.refused("polvo", main, json!({ "name": "trap" }));
    assert!(
        trap.contains("put the text in quotes, or in a block"),
        "{trap}"
    );
    // A file of the host that an agent linked into the folder is not read.
    std::os::unix::fs::symlink(
        fx.tmp.path().join("data/install.key"),
        folder.join("key.yaml"),
    )
    .unwrap();
    assert_eq!(
        fx.refused("polvo", main, json!({ "name": "key" })),
        "there is no file workflows/key.yaml"
    );

    fx.run_workflow(json!({ "name": "build-review", "input": { "pr": 12 } }));
    fx.until_states(&["running", "waiting", "waiting", "waiting"])
        .await;
    let run = &fx.runs().await[0];
    assert_eq!(run["name"], "build-review");
    assert_eq!(run["steps"][2]["type"], "condition");
    assert!(run["steps"][2].get("agent_id").is_none());
    let task = &fx.messages(&fx.chat_of(0).await)[0].text;
    assert!(task.contains("\n\nInput:\n{\n  \"pr\": 12\n}\n"), "{task}");

    // The folder is one of the space's in Files.
    let uri = format!(
        "/api/v1/spaces/{}/file?root=workflows&path=build-review.yaml",
        fx.space_id
    );
    let (status, body) = fx.http("GET", &uri, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["text"], example);
}

#[tokio::test]
async fn workflow_steps_and_delegations_share_the_limit_of_teammates_at_work() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    let main = &fx.thread_id;
    fx.ended_turn();
    // One more step than the space runs teammates at once, none waiting for another.
    let steps: Vec<Value> = (0..=MAX_ACTIVE_TEAMMATE_TURNS)
        .map(|n| step(&format!("s{n}"), "ada", &format!("Task {n}"), &[]))
        .collect();
    fx.run_workflow(json!({ "workflow": { "steps": steps } }));
    let chats = || fx.storage.list_threads(&fx.space_id).unwrap().len();
    wait_until(SOON, || chats() == 1 + MAX_ACTIVE_TEAMMATE_TURNS).await;
    // Every step is running for the engine; the sixth has no turn and waits for a place.
    let running: Vec<String> = vec!["running".into(); MAX_ACTIVE_TEAMMATE_TURNS + 1];
    assert_eq!(fx.states().await, running);
    let runs = fx.runs().await;
    let without_chat = |runs: &[Value]| {
        let steps = runs[0]["steps"].as_array().unwrap();
        steps
            .iter()
            .filter(|s| s.get("thread_id").is_none())
            .count()
    };
    assert_eq!(without_chat(&runs), 1);

    // The limit is the space's: a delegation is refused while the steps hold every place.
    let delegate = || {
        fx.call(
            &fx.turns,
            "polvo",
            main,
            "delegate_task",
            json!({ "agent": "ada", "task": "One more" }),
        )
    };
    let refused = delegate();
    assert_eq!(
        refused.output["message"],
        "5 teammates are working in this space. Delegate this later."
    );
    assert_eq!(chats(), 1 + MAX_ACTIVE_TEAMMATE_TURNS);

    // When a turn ends, the waiting step takes its place.
    let first = fx.chat_of(0).await;
    let run_id = fx
        .storage
        .get_thread_snapshot(&fx.space_id, &first)
        .unwrap()
        .runs[0]
        .id
        .clone();
    wait_until(SOON, || {
        let chat = fx
            .storage
            .get_thread_snapshot(&fx.space_id, &first)
            .unwrap();
        chat.runs[0].status == RunState::Running
    })
    .await;
    fx.turns.runtime.cancel(&run_id).await;
    wait_until(SOON, || chats() == 2 + MAX_ACTIVE_TEAMMATE_TURNS).await;
    assert_eq!(without_chat(&fx.runs().await), 0);
    assert!(delegate().is_error);
}

/// A runtime whose turns never end and that never comes back from a stop.
struct NeverStops;

#[async_trait::async_trait]
impl Runtime for NeverStops {
    async fn run_turn(&self, _req: TurnRequest, sink: Sender<RuntimeEvent>) {
        let _ = sink.send(RuntimeEvent::RunStarted).await;
        std::future::pending::<()>().await;
    }

    async fn cancel(&self, _run_id: &RunId) {
        std::future::pending::<()>().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_stop_that_does_not_return_answers_as_stopping_and_refuses_a_retry() {
    let fx = Fixture::with_runtime(Arc::new(NeverStops));
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    let run_id = fx
        .run_workflow(json!({ "workflow": { "steps": [step("build", "ada", "Build it.", &[])] } }));
    fx.until_states(&["running"]).await;
    let chat = fx.chat_of(0).await;
    wait_until(SOON, || {
        let chat = fx.storage.get_thread_snapshot(&fx.space_id, &chat).unwrap();
        chat.runs[0].status == RunState::Running
    })
    .await;

    // The clock is paused: the request's limit passes as soon as nothing else can move.
    let (status, body) = fx.post(&format!("{run_id}/cancel")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["run"]["state"], "cancelled");
    assert_eq!(body["run"]["stopping"], true);
    assert_eq!(fx.runs().await[0]["stopping"], true);
    let (status, body) = fx.post(&format!("{run_id}/steps/build/retry")).await;
    assert_eq!(
        (status, &body["error"]["code"]),
        (StatusCode::CONFLICT, &json!("workflow_run_stopping"))
    );
    assert_eq!(fx.states().await, ["cancelled"]);
}
