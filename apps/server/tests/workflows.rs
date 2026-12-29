mod support;

use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use http::StatusCode;
use polvo::delegation::MAX_ACTIVE_TEAMMATE_TURNS;
use polvo::runtime::tools::{ScopedToolExtras, ScopedToolOutcome, execute_scoped_tool_with};
use polvo::runtime::{Runtime, RuntimeEvent, ScriptedRuntime, TurnRequest};
use polvo::storage::Storage;
use polvo::turns::Turns;
use polvo::types::NOT_TRIED_AGAIN;
use polvo::types::{GivenTask, MessageRecord, MessageRole, RunId, RunOutcome, RunState, ThreadId};
use polvo::workflows::{self, TURN_HOOKS};
use sandcrab_workflow::{Engine, RunFilter, SqliteStore, WorkflowStore};
use serde_json::{Value, json};
use support::{Fixture, connect_echo, install_echo, the_action_places, wait_until};
use tokio::sync::mpsc::Sender;

const SOON: Duration = Duration::from_secs(5);

/// The turns of some teammates fail or never end; every other turn is the scripted agent's.
struct Team {
    scripted: ScriptedRuntime,
    failing: HashSet<&'static str>,
    /// An agent whose first turn fails and whose later turns work.
    failing_once: Mutex<HashSet<&'static str>>,
    /// The first turn of all runs an action and ends so.
    acting_once: Mutex<Option<RunOutcome>>,
}

impl Team {
    fn new(delay_ms: u64) -> Self {
        Self {
            scripted: ScriptedRuntime::new(delay_ms),
            failing: HashSet::new(),
            failing_once: Mutex::default(),
            acting_once: Mutex::default(),
        }
    }
}

#[async_trait::async_trait]
impl Runtime for Team {
    async fn run_turn(&self, req: TurnRequest, sink: Sender<RuntimeEvent>) {
        let acted = self.acting_once.lock().unwrap().take();
        if let Some(outcome) = acted {
            req.ran_an_action.store(true, Ordering::Relaxed);
            let error = None;
            let _ = sink
                .send(RuntimeEvent::RunFinished { outcome, error })
                .await;
            return;
        }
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
                ..Default::default()
            },
        )
    }

    /// Saves a workflow in the space, as an agent writes the file. JSON is YAML too.
    fn save_workflow(&self, name: &str, steps: Value) {
        let folder = self.space_dir.join("workflows");
        std::fs::create_dir_all(&folder).unwrap();
        let text = json!({ "steps": steps }).to_string();
        std::fs::write(folder.join(format!("{name}.yaml")), text).unwrap();
    }

    /// The main agent saves a workflow and starts it from the main chat. Returns the id of the run.
    fn run_workflow(&self, name: &str, steps: Value, input: Value) -> String {
        self.save_workflow(name, steps);
        let input = json!({ "name": name, "input": input });
        let outcome = self.call(&self.turns, "polvo", &self.thread_id, "run_workflow", input);
        assert!(!outcome.is_error, "{:?}", outcome.output);
        outcome.output["run_id"].as_str().unwrap().to_string()
    }

    /// The teammates' turns of the space that have not ended.
    fn turns_at_work(&self) -> usize {
        let count = self.storage.count_active_teammate_turns(&self.space_id);
        count.unwrap()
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
    let steps = json!([
        step("build", "ada", "Build the thing.\nWith care.", &[]),
        step("review", "vero", "Review the thing.", &["build"]),
    ]);
    let run_id = fx.run_workflow("pair", steps, json!("PR 12"));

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
    let steps = json!([
        step("review", "ada", "Review it.", &[]),
        { "id": "changes-wanted", "type": "condition", "depends_on": ["review"],
          "with": { "step": "review", "contains": "VERDICT: CHANGES" } },
        step("fix", "ada", "Fix it.", &["changes-wanted", "review"]),
    ]);
    fx.run_workflow("check", steps, Value::Null);

    fx.until_states(&["done", "skipped", "skipped"]).await;
    assert_eq!(fx.runs().await[0]["state"], "done");
    wait_until(SOON, || fx.ends().len() == 1).await;
    let text = &fx.ends()[0].text;
    assert!(text.starts_with("Workflow check: done\n\n- review: done\n- changes-wanted: skipped: the output of review contains \"VERDICT: CHANGES\" is false\n- fix: skipped\n\nResult of review:\n"), "{text}");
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
    let steps = json!([
        step("build", "ada", "Build it.", &[]),
        step("review", "vero", "Review it.", &["build"]),
    ]);
    let run_id = fx.run_workflow("pair", steps, Value::Null);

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
    fx.run_workflow("solo", json!([build]), Value::Null);

    fx.until_states(&["done"]).await;
    // One chat for each try.
    assert_eq!(fx.storage.list_threads(&fx.space_id).unwrap().len(), 3);
    wait_until(SOON, || fx.ends().len() == 1).await;
    assert_eq!(fx.ends()[0].step_outcome, Some(RunOutcome::Succeeded));
}

/// An action is never repeated by itself, so `retry` does not repeat a turn that ran one. The
/// owner decides: Retry on the card runs it again.
#[tokio::test]
async fn retry_in_the_file_does_not_repeat_a_turn_in_which_an_action_ran() {
    for outcome in [RunOutcome::Failed, RunOutcome::Cancelled] {
        let mut team = Team::new(20);
        team.acting_once = Mutex::new(Some(outcome));
        let fx = Fixture::with_runtime(Arc::new(team));
        fx.add_agent("ada", "Ada");
        fx.ended_turn();
        let mut build = step("build", "ada", "Build it.", &[]);
        build["retry"] = json!(2);
        let run_id = fx.run_workflow("solo", json!([build]), Value::Null);

        fx.until_states(&["failed"]).await;
        // The main chat and the one turn, which the card still leads to.
        assert_eq!(fx.storage.list_threads(&fx.space_id).unwrap().len(), 2);
        let acted = fx.chat_of(0).await;
        wait_until(SOON, || fx.ends().len() == 1).await;
        let told = &fx.ends()[0].text;
        assert!(told.contains("An action ran in this turn"), "{told}");

        let (status, body) = fx.post(&format!("{run_id}/steps/build/retry")).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        fx.until_states(&["done"]).await;
        assert_ne!(fx.chat_of(0).await, acted);
    }
}

/// The turn may have run an action, and the step cannot read how it ended.
#[tokio::test]
async fn retry_in_the_file_does_not_repeat_a_turn_whose_end_cannot_be_read() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    let db = rusqlite::Connection::open(fx.services.data_dir.join("polvo.sqlite3")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER damage AFTER UPDATE OF outcome ON runs WHEN NEW.outcome = 'succeeded'
         BEGIN UPDATE runs SET outcome = 'damaged' WHERE id = NEW.id; END",
    )
    .unwrap();
    let mut build = step("build", "ada", "Build it.", &[]);
    build["retry"] = json!(2);
    fx.run_workflow("solo", json!([build]), Value::Null);

    fx.until_states(&["failed"]).await;
    // The main chat and the one turn.
    assert_eq!(fx.storage.list_threads(&fx.space_id).unwrap().len(), 2);
    wait_until(SOON, || fx.ends().len() == 1).await;
    let told = &fx.ends()[0].text;
    assert!(told.contains("Polvo cannot tell whether"), "{told}");
}

#[tokio::test]
async fn stop_ends_the_running_turn_and_a_retry_goes_on_to_the_end() {
    let team = Arc::new(Team::new(60_000));
    let fx = Fixture::with_runtime(team.clone());
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    let steps = json!([
        step("build", "ada", "Build it.", &[]),
        step("review", "ada", "Review it.", &["build"]),
    ]);
    let run_id = fx.run_workflow("pair", steps, Value::Null);
    fx.until_states(&["running", "waiting"]).await;
    let chat = fx.chat_of(0).await;
    let state_of = |chat: &ThreadId| {
        let chat = fx.storage.get_thread_snapshot(&fx.space_id, chat);
        chat.unwrap().runs[0].status
    };
    wait_until(SOON, || state_of(&chat) == RunState::Running).await;
    // The turn says that a step waits for it, and which chat started the workflow.
    let turn = fx.storage.get_thread_snapshot(&fx.space_id, &chat).unwrap();
    let given_by = GivenTask {
        from_thread_id: fx.thread_id.clone(),
        workflow_step: true,
    };
    assert_eq!(turn.runs[0].task, Some(given_by));

    let (status, body) = fx.post(&format!("{run_id}/cancel")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["run"]["state"], "cancelled");
    assert_eq!(body["run"]["stopping"], false);
    assert_eq!(fx.states().await, ["cancelled", "waiting"]);
    // The stop answers when the teammate's turn has ended, not when it was told to.
    assert_eq!(state_of(&chat), RunState::Cancelled);
    wait_until(SOON, || fx.ends().len() == 1).await;
    assert_eq!(fx.ends()[0].step_outcome, Some(RunOutcome::Cancelled));
    assert!(
        fx.ends()[0]
            .text
            .starts_with("Workflow pair: stopped\n\n- build: stopped\n- review: waiting")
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
async fn an_agent_of_a_step_that_waits_gets_another_name_only_when_the_run_has_ended() {
    let fx = Fixture::with_runtime(Arc::new(Team::new(60_000)));
    fx.add_agent("ada", "Ada");
    fx.add_agent("vero", "Vero");
    fx.ended_turn();
    let steps = json!([
        step("build", "ada", "Build it.", &[]),
        step("review", "vero", "Review it.", &["build"]),
    ]);
    let run_id = fx.run_workflow("pair", steps, Value::Null);
    fx.until_states(&["running", "waiting"]).await;
    let uri = format!("/api/v1/spaces/{}/agents/vero", fx.space_id);
    let nexo = json!({ "name": "Nexo" });

    let (status, body) = fx.http("PATCH", &uri, Some(nexo.clone())).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "agent_busy");
    assert!(fx.space_dir.join("agents/vero").is_dir());

    let (status, body) = fx.post(&format!("{run_id}/cancel")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = fx.http("PATCH", &uri, Some(nexo)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["id"], "nexo");
}

#[tokio::test]
async fn a_turn_that_a_restart_cut_off_fails_its_step_and_the_chat_is_told_once() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    fx.run_workflow(
        "solo",
        json!([step("build", "ada", "Build it.", &[])]),
        Value::Null,
    );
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
    fx.run_workflow("solo", json!([build]), Value::Null);
    fx.until_states(&["running"]).await;
    let cut_off = fx.chat_of(0).await;

    let _server = fx.restarted(Arc::new(ScriptedRuntime::new(20))).await;
    fx.until_states(&["done"]).await;
    assert_ne!(fx.chat_of(0).await, cut_off);
    wait_until(SOON, || fx.ends().len() == 1).await;
    assert_eq!(fx.ends()[0].step_outcome, Some(RunOutcome::Succeeded));
}

/// The server that knew whether the action ran is gone, so a call is enough.
#[tokio::test]
async fn a_step_whose_turn_called_an_action_is_not_tried_again_after_a_restart() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    let mut build = step("build", "ada", "Build it.", &[]);
    build["retry"] = json!(1);
    fx.run_workflow("solo", json!([build]), Value::Null);
    let chat = fx.chat_of(0).await;
    let turn = fx.storage.get_thread_snapshot(&fx.space_id, &chat).unwrap();
    let call = json!({
        "tool_call_id": "c1",
        "name": "mcp__polvo__run_action",
        "input": { "action": "echo.say" },
    });
    let run_id = Some(&turn.runs[0].id);
    fx.storage
        .record_simple_event(&fx.space_id, &chat, run_id, "tool.started", &call)
        .unwrap();

    let _server = fx.restarted(Arc::new(ScriptedRuntime::new(20))).await;
    fx.until_states(&["failed"]).await;
    assert_eq!(fx.chat_of(0).await, chat);
    wait_until(SOON, || fx.ends().len() == 1).await;
    let told = &fx.ends()[0].text;
    assert!(told.contains("The turn called an action"), "{told}");
}

#[tokio::test]
async fn a_run_that_ended_while_its_chat_was_busy_is_told_when_the_chat_is_free() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    let busy = fx.queue_turn(&fx.thread_id);
    fx.run_workflow(
        "solo",
        json!([step("build", "ada", "Build it.", &[])]),
        Value::Null,
    );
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
    // A saved workflow with one step for an agent, and the call that runs it.
    let one = |agent: &str| {
        fx.save_workflow(agent, json!([step("a", agent, "Work", &[])]));
        json!({ "name": agent })
    };

    let outcome = fx.call(&fx.turns, "ada", main, "run_workflow", one("ben"));
    assert_eq!(outcome.output["error"], "main_agent_required");

    // Every target is checked before anything starts: the first step's agent is fine.
    let uri = format!("/api/v1/spaces/{}/agents/polvo", fx.space_id);
    let only_ada = Some(json!({ "delegates": ["ada"] }));
    assert_eq!(fx.http("PATCH", &uri, only_ada).await.0, StatusCode::OK);
    let two = json!([
        step("a", "ada", "Work", &[]),
        step("b", "ben", "Work", &["a"])
    ]);
    fx.save_workflow("two", two);
    assert_eq!(
        fx.refused("polvo", main, json!({ "name": "two" })),
        "agent `polvo` cannot delegate to `ben`"
    );
    assert_eq!(
        fx.refused("polvo", main, one("nobody")),
        "missing agent `nobody`"
    );
    // A workflow is a saved file: one that comes with the call is not run.
    let inline = json!({ "workflow": { "steps": [step("a", "ada", "Work", &[])] } });
    assert_eq!(fx.refused("polvo", main, inline), "name is required");
    assert_eq!(fx.refused("polvo", main, json!({})), "name is required");
    fx.save_workflow(
        "bad",
        json!([{ "id": "a", "type": "agent_turn", "with": { "agent": "ada" } }]),
    );
    assert_eq!(
        fx.refused("polvo", main, json!({ "name": "bad" })),
        "step a: a step needs an `agent` and a `task`, or `chat: origin`"
    );
    fx.save_workflow("unknown", json!([{ "id": "a", "type": "send_mail" }]));
    assert_eq!(
        fx.refused("polvo", main, json!({ "name": "unknown" })),
        "step a: no step type named send_mail is registered"
    );
    assert!(fx.runs().await.is_empty());
    assert_eq!(fx.storage.list_threads(&fx.space_id).unwrap().len(), 1);

    // The agent itself is a target it may always name. Its step chat starts no workflow of its own.
    let outcome = fx.call(&fx.turns, "polvo", main, "run_workflow", one("polvo"));
    assert!(!outcome.is_error, "{:?}", outcome.output);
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

    // Nor is anything that is not a regular file: reading a pipe would never return.
    let pipe = std::process::Command::new("mkfifo")
        .arg(folder.join("pipe.yaml"))
        .status();
    assert!(pipe.unwrap().success());
    assert_eq!(
        fx.refused("polvo", main, json!({ "name": "pipe" })),
        "there is no file workflows/pipe.yaml"
    );
    // Nor a file that is larger than a text file of the space may be.
    let large = format!("# {}\n{example}", "x".repeat(2 * 1024 * 1024));
    std::fs::write(folder.join("large.yaml"), large).unwrap();
    assert_eq!(
        fx.refused("polvo", main, json!({ "name": "large" })),
        "workflows/large.yaml is not text, or is larger than 2 MiB"
    );
    // A workflow is a page of text: a long one of odd shape would keep the parser busy.
    let long = format!("# {}\n{example}", "x".repeat(64 * 1024));
    std::fs::write(folder.join("long.yaml"), long).unwrap();
    assert_eq!(
        fx.refused("polvo", main, json!({ "name": "long" })),
        "workflows/long.yaml is larger than 64 KiB"
    );
    std::fs::write(folder.join("bytes.yaml"), [0xff, 0, 1]).unwrap();
    assert_eq!(
        fx.refused("polvo", main, json!({ "name": "bytes" })),
        "workflows/bytes.yaml is not text, or is larger than 2 MiB"
    );

    let started = json!({ "name": "build-review", "input": { "pr": 12 } });
    let outcome = fx.call(&fx.turns, "polvo", main, "run_workflow", started);
    assert!(!outcome.is_error, "{:?}", outcome.output);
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
    fx.run_workflow("wide", json!(steps), Value::Null);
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

/// As the live runtime: a stop is a signal, and the turn ends some time after it, when the
/// sandbox is closed and the memory saved.
struct StopsLate {
    after: Duration,
    told: Mutex<HashSet<RunId>>,
    stop: tokio::sync::Notify,
}

impl StopsLate {
    fn fixture(after: Duration) -> Fixture {
        let fx = Fixture::with_runtime(Arc::new(Self {
            after,
            told: Mutex::default(),
            stop: tokio::sync::Notify::new(),
        }));
        fx.add_agent("ada", "Ada");
        fx.ended_turn();
        fx
    }
}

#[async_trait::async_trait]
impl Runtime for StopsLate {
    async fn run_turn(&self, req: TurnRequest, sink: Sender<RuntimeEvent>) {
        let _ = sink.send(RuntimeEvent::RunStarted).await;
        loop {
            let stop = self.stop.notified();
            if self.told.lock().unwrap().contains(&req.run_id) {
                break;
            }
            stop.await;
        }
        tokio::time::sleep(self.after).await;
        let (outcome, error) = (RunOutcome::Cancelled, None);
        let _ = sink
            .send(RuntimeEvent::RunFinished { outcome, error })
            .await;
    }

    async fn cancel(&self, run_id: &RunId) {
        self.told.lock().unwrap().insert(run_id.clone());
        self.stop.notify_waiters();
    }
}

impl Fixture {
    /// Starts a workflow of one step and waits until its turn runs. Returns the run and the chat.
    async fn one_step_at_work(&self) -> (String, ThreadId) {
        let steps = json!([step("build", "ada", "Build it.", &[])]);
        let run_id = self.run_workflow("solo", steps, Value::Null);
        let chat = self.chat_of(0).await;
        wait_until(SOON, || {
            let chat = self.storage.get_thread_snapshot(&self.space_id, &chat);
            chat.unwrap().runs[0].status == RunState::Running
        })
        .await;
        (run_id, chat)
    }
}

// The clock of these two is paused: it moves on only when nothing else can, so the turn's three
// or thirty seconds and the request's ten pass in their order, and at once.

#[tokio::test(start_paused = true)]
async fn a_stop_answers_when_the_turn_has_ended_so_a_retry_starts_no_turn_beside_it() {
    let fx = StopsLate::fixture(Duration::from_secs(3));
    let (run_id, chat) = fx.one_step_at_work().await;

    let (status, body) = fx.post(&format!("{run_id}/cancel")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["run"]["state"], "cancelled");
    assert_eq!(body["run"]["stopping"], false);
    // The turn took its time to end, and the stop waited for it.
    assert_eq!(fx.turns_at_work(), 0);

    let (status, body) = fx.post(&format!("{run_id}/steps/build/retry")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    fx.until_states(&["running"]).await;
    assert_ne!(fx.chat_of(0).await, chat);
    assert_eq!(fx.turns_at_work(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_stop_that_takes_longer_than_the_request_waits_answers_as_stopping_and_refuses_a_retry() {
    let fx = StopsLate::fixture(Duration::from_secs(30));
    let (run_id, chat) = fx.one_step_at_work().await;

    // The request waits ten seconds; the turn needs thirty to end.
    let (status, body) = fx.post(&format!("{run_id}/cancel")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["run"]["state"], "cancelled");
    assert_eq!(body["run"]["stopping"], true);
    assert_eq!(fx.runs().await[0]["stopping"], true);
    assert_eq!(fx.turns_at_work(), 1);
    let (status, body) = fx.post(&format!("{run_id}/steps/build/retry")).await;
    assert_eq!(
        (status, &body["error"]["code"]),
        (StatusCode::CONFLICT, &json!("workflow_run_stopping"))
    );
    assert_eq!(fx.states().await, ["cancelled"]);
    assert_eq!(fx.turns_at_work(), 1);

    // When the turn has ended the stop is over, and the step can be tried again.
    tokio::time::sleep(Duration::from_secs(30)).await;
    for _ in 0..250 {
        if fx.runs().await[0]["stopping"] == false {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(fx.runs().await[0]["stopping"], false);
    assert_eq!(fx.turns_at_work(), 0);
    let (status, body) = fx.post(&format!("{run_id}/steps/build/retry")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    fx.until_states(&["running"]).await;
    assert_ne!(fx.chat_of(0).await, chat);
    assert_eq!(fx.turns_at_work(), 1);
}

#[tokio::test]
async fn a_step_whose_turn_is_gone_with_its_chat_fails_and_leaves_no_empty_chat() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    fx.run_workflow(
        "solo",
        json!([step("build", "ada", "Build it.", &[])]),
        Value::Null,
    );
    let chat = fx.chat_of(0).await;
    let turn = fx.storage.get_thread_snapshot(&fx.space_id, &chat);
    let turn = turn.unwrap().runs[0].id.clone();
    // The turn ended and the owner deleted its chat, and the engine saved neither: the server
    // died first.
    let ended = RunOutcome::Succeeded;
    fx.storage
        .record_run_finished(&fx.space_id, &chat, &turn, ended, None)
        .unwrap();
    fx.storage.delete_thread(&fx.space_id, &chat).unwrap();
    let chats = fx.storage.list_threads(&fx.space_id).unwrap().len();

    let _server = fx.restarted(Arc::new(ScriptedRuntime::new(20))).await;
    fx.until_states(&["failed"]).await;
    assert_eq!(fx.runs().await[0]["state"], "failed");
    assert_eq!(fx.storage.list_threads(&fx.space_id).unwrap().len(), chats);
    assert_eq!(fx.turns_at_work(), 0);
    wait_until(SOON, || fx.ends().len() == 1).await;
    let text = &fx.ends()[0].text;
    assert!(
        text.contains("build failed:\nits turn is gone: its chat was deleted\n\nPolvo cannot tell"),
        "{text}"
    );
}

#[tokio::test]
async fn the_runs_of_an_older_polvo_move_into_its_database_and_their_file_goes() {
    let fx = Fixture::new(0);
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    for name in ["first", "second"] {
        let steps = json!([step("build", "ada", "Build it.", &[])]);
        fx.run_workflow(name, steps, Value::Null);
        fx.until_states(&["done"]).await;
    }
    wait_until(SOON, || fx.ends().len() == 2).await;
    let before = fx.runs().await;
    // As v0.1.15 left them: the runs are in a file of their own.
    let database = fx.services.data_dir.join("polvo.sqlite3");
    let old = fx.services.data_dir.join("workflows.sqlite3");
    let runs = SqliteStore::open(&database).unwrap();
    let runs = runs.list(&RunFilter::default()).unwrap();
    let old_store = SqliteStore::open(&old).unwrap();
    for run in runs.iter().rev() {
        old_store.save(run).unwrap();
    }
    drop(old_store);
    let conn = rusqlite::Connection::open(&database).unwrap();
    conn.execute_batch("DROP TABLE workflow_steps; DROP TABLE workflow_runs;")
        .unwrap();

    let _server = fx.restarted(Arc::new(ScriptedRuntime::new(0))).await;
    assert_eq!(fx.runs().await, before);
    assert!(!old.exists());
    // Told once, before the move.
    assert_eq!(fx.ends().len(), 2);
}

#[tokio::test]
async fn a_damaged_file_of_older_runs_stops_the_start_and_says_what_to_move_away() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("workflows.sqlite3");
    std::fs::write(&file, "This is not a database. ".repeat(100)).unwrap();
    let storage = Storage::open(&dir.path().join("polvo.sqlite3")).unwrap();
    let runtime = Arc::new(ScriptedRuntime::new(0));
    let turns = Turns::new(storage, runtime, TURN_HOOKS, dir.path().to_path_buf());

    let refused = workflows::open(&turns, dir.path()).err().unwrap();
    let said = format!("{refused:#}");
    assert!(said.contains(&file.display().to_string()), "{said}");
    assert!(said.contains("move it away"), "{said}");
    assert!(said.contains("the chats are not"), "{said}");
    assert!(said.contains("not a database"), "{said}");
    // Nothing was put in its place: the file is the owner's to look at.
    assert!(std::fs::read(&file).unwrap().starts_with(b"This is not"));
}

fn say(id: &str, depends_on: &[&str]) -> Value {
    json!({ "id": id, "type": "action", "depends_on": depends_on, "with": { "action": "echo.say" } })
}

/// A step of a run as the engine saved it: what it put out, and why it failed.
fn saved_step(fx: &Fixture, run_id: &str, step: usize) -> (Option<String>, Option<String>) {
    let engine = fx.turns.workflows().unwrap();
    let run = engine.run(&sandcrab_workflow::RunId::new(run_id));
    let step = run.unwrap().unwrap().steps.swap_remove(step);
    (step.output, step.error)
}

#[tokio::test]
async fn an_action_step_gets_its_input_the_whole_reply_before_it_and_the_connection() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    // The action answers with what it read.
    install_echo(&fx, "cat");
    connect_echo(&fx, true).await;
    // Longer than what a chat gets of a teammate's reply. The scripted agent says its task back.
    let long_task = format!("Write it all down. {}", "word ".repeat(4_000));
    let mut post = say("post", &["write"]);
    post["with"]["input"] = json!({ "text": "Hello" });
    let steps = json!([
        step("write", "ada", &long_task, &[]),
        post,
        step("read", "ada", "Read it.", &["post"]),
    ]);
    let run_id = fx.run_workflow("post", steps, json!("the input of the run"));
    fx.until_states(&["done", "done", "done"]).await;

    // The action is named on the card, and is no teammate's turn.
    let run = &fx.runs().await[0];
    assert_eq!(run["steps"][1]["title"], "echo.say");
    assert!(run["steps"][1].get("thread_id").is_none());

    let (output, _) = saved_step(&fx, &run_id, 1);
    let read: Value = serde_json::from_str(&output.unwrap()).unwrap();
    assert_eq!(read["input"], json!({ "text": "Hello" }));
    assert_eq!(read["event"], Value::Null);
    assert_eq!(read["settings"], json!({ "channel": "C1" }));
    // It got the secret, and Polvo masked it in what the action printed.
    assert_eq!(read["credentials"], json!({ "token": "***" }));
    // The whole reply, from its first word.
    let reply = read["results"]["write"].as_str().unwrap();
    assert!(reply.chars().count() > 20_000, "{}", reply.len());
    assert!(
        reply.starts_with("Acknowledged: Write it all down."),
        "{reply}"
    );
    assert!(reply.ends_with("Scripted reply complete."), "{reply}");

    // A teammate still reads the end of a long result only. An action has no chat, so the
    // note does not send the reader to one.
    let task = &fx.messages(&fx.chat_of(2).await)[0].text;
    assert!(
        task.starts_with(
            "Read it.\n\nInput:\nthe input of the run\n\nResult of post:\n\
             [Start omitted: this is the end of a longer result.]\n…"
        ),
        "{task}"
    );
    assert!(task.chars().count() < 13_000, "{}", task.len());

    // Without an `input` of its own, the step gets none: what the run was started with never
    // becomes it, so it cannot take the place of a result of a step before.
    fx.run_workflow(
        "plain",
        json!([say("post", &[])]),
        json!({ "text": "of the run" }),
    );
    wait_until(SOON, || fx.ends().len() == 2).await;
    let plain = fx.turns.workflows().unwrap();
    let plain = plain.runs(&RunFilter::default()).unwrap().swap_remove(0);
    let read: Value = serde_json::from_str(plain.steps[0].output.as_ref().unwrap()).unwrap();
    assert_eq!(read["input"], Value::Null);
    assert!(
        !plain.steps[0]
            .output
            .as_ref()
            .unwrap()
            .contains("of the run")
    );
}

#[tokio::test]
async fn an_action_step_needs_its_extension_connected_in_the_space() {
    let fx = Fixture::new(300);
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    install_echo(&fx, "cat");
    let steps = json!([
        step("write", "ada", "Write it.", &[]),
        say("post", &["write"])
    ]);
    fx.save_workflow("post", steps.clone());

    // Not connected: no run starts.
    let message = fx.refused("polvo", &fx.thread_id, json!({ "name": "post" }));
    assert_eq!(
        message,
        "step post: the extension echo is not connected in this space. The owner connects it in the settings"
    );
    assert!(fx.runs().await.is_empty());

    // Connected when the run started, and removed before the step's turn came.
    connect_echo(&fx, true).await;
    let run_id = fx.run_workflow("post", steps, Value::Null);
    connect_echo(&fx, false).await;
    fx.until_states(&["done", "failed"]).await;
    let (_, error) = saved_step(&fx, &run_id, 1);
    assert_eq!(
        error.unwrap(),
        "the extension echo is not connected in this space. The owner connects it in the settings"
    );

    // An action that the extension does not have starts no run either.
    connect_echo(&fx, true).await;
    let mut other = say("post", &[]);
    other["with"]["action"] = json!("echo.shout");
    fx.save_workflow("shout", json!([other]));
    let message = fx.refused("polvo", &fx.thread_id, json!({ "name": "shout" }));
    assert_eq!(
        message,
        "step post: extension echo has no action echo.shout"
    );
    assert_eq!(fx.runs().await.len(), 1);
}

/// The manifest gained a credential after the space connected. The space is connected when it
/// has given every one, so the action does not run, and the step says what the page says. The
/// start of a run asks the same, and refuses the run whole.
#[tokio::test]
async fn an_action_step_fails_while_the_connection_lacks_a_credential() {
    let fx = Fixture::new(300);
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    install_echo(&fx, "touch ran; cat");
    connect_echo(&fx, true).await;
    // The run starts while the connection is whole. The teammate goes first.
    let steps = json!([
        step("write", "ada", "Write it.", &[]),
        say("post", &["write"])
    ]);
    let run_id = fx.run_workflow("post", steps, Value::Null);
    let dir = fx.services.data_dir.join("extensions/echo");
    let manifest = json!({
        "api": 0,
        "title": "Echo",
        "credentials": [
            { "key": "token", "label": "Token" },
            { "key": "signing_secret", "label": "Signing secret" },
        ],
        "actions": { "say": { "description": "Says it", "run": ["sh", "say.sh"] } },
    });
    std::fs::write(dir.join("extension.yaml"), manifest.to_string()).unwrap();

    fx.until_states(&["done", "failed"]).await;
    let (_, error) = saved_step(&fx, &run_id, 1);
    let needed =
        "Signing secret is needed for the extension echo. The owner gives it in the settings";
    assert_eq!(error.unwrap(), needed);
    assert!(!dir.join("ran").exists());

    // A new run is refused up front, with the same words.
    let message = fx.refused("polvo", &fx.thread_id, json!({ "name": "post" }));
    assert_eq!(message, format!("step post: {needed}"));
    // So is a run for a connection that Polvo cannot read.
    let unreadable = "UPDATE extension_connections SET encrypted_credentials = 'broken'";
    rusqlite::Connection::open(fx.services.data_dir.join(polvo::storage::DATABASE_FILE))
        .unwrap()
        .execute(unreadable, [])
        .unwrap();
    let message = fx.refused("polvo", &fx.thread_id, json!({ "name": "post" }));
    assert!(message.starts_with("step post: "), "{message}");
    assert!(message.contains("connect again"), "{message}");
    assert_eq!(fx.runs().await.len(), 1);
}

/// Each action is a sandbox, and the engine starts every step that is ready.
#[tokio::test(flavor = "multi_thread")]
async fn at_most_two_actions_run_at_once_and_the_others_wait() {
    let fx = Fixture::new(20);
    fx.ended_turn();
    // Each leaves a folder while it runs, and says so if it sees more than two.
    let script = "mkdir -p running && mkdir running/$$ || exit 1
[ $(ls running | wc -l) -le 2 ] || touch crowded
sleep 0.3
rmdir running/$$
echo '{}'";
    install_echo(&fx, script);
    connect_echo(&fx, true).await;
    let ids = ["a", "b", "c", "d", "e", "f"];
    let steps: Vec<Value> = ids.iter().map(|id| say(id, &[])).collect();
    fx.run_workflow("flood", json!(steps), Value::Null);
    fx.until_states(&["done"; 6]).await;
    assert!(
        !fx.services
            .data_dir
            .join("extensions/echo/crowded")
            .exists()
    );
}

#[tokio::test]
async fn an_action_that_a_restart_cut_off_is_not_run_again_until_retry_by_hand() {
    let _places = the_action_places().await;
    let fx = Fixture::new(20);
    fx.ended_turn();
    let ran = fx.services.data_dir.join("ran");
    let times_run = || std::fs::read_to_string(&ran).unwrap_or_default().len();
    // The action has its effect, and is then still at work when the server stops. In this test
    // nothing kills it as the end of a real server would, so it ends when it is told to.
    let over = fx.services.data_dir.join("over");
    let script = "printf x >> {ran}; until [ -e {over} ]; do sleep 0.05; done; echo '{}'";
    let script = script.replace("{ran}", &ran.display().to_string());
    install_echo(&fx, &script.replace("{over}", &over.display().to_string()));
    connect_echo(&fx, true).await;
    // Two, so that they keep both places for actions.
    let steps = json!([say("post", &[]), say("pay", &[])]);
    let run_id = fx.run_workflow("post", steps, Value::Null);
    wait_until(SOON, || times_run() == 2).await;
    // An action takes no place of the five teammates at work.
    assert_eq!(fx.turns_at_work(), 0);

    // Both fail though no place is free: a try that was cut off waits for none, and for no
    // sandbox.
    let _server = fx.restarted(Arc::new(ScriptedRuntime::new(20))).await;
    fx.until_states(&["failed", "failed"]).await;
    let (_, error) = saved_step(&fx, &run_id, 0);
    assert_eq!(
        error.unwrap(),
        "Polvo stopped while echo.say ran, or before its end was saved. It may already have had \
         its effect, so it was not run again. Check, then use Retry to run it again"
    );
    // A second restart starts nothing either.
    let _server = fx.restarted(Arc::new(ScriptedRuntime::new(20))).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(times_run(), 2);

    // The owner decides: Retry on the card runs it again. The two that were cut off end now.
    std::fs::write(over, "").unwrap();
    let (status, body) = fx.post(&format!("{run_id}/steps/post/retry")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    fx.until_states(&["done", "failed"]).await;
    assert_eq!(times_run(), 3);
}

/// A step that waits for its turn among the actions has not started its action. Nothing is
/// written down for it, so a restart then would run it, and not fail it as one that may have
/// had its effect.
#[tokio::test]
async fn an_action_step_is_written_down_as_started_only_when_its_program_starts() {
    let _places = the_action_places().await;
    let fx = Fixture::new(20);
    fx.ended_turn();
    let started = || {
        let db = fx.services.data_dir.join(polvo::storage::DATABASE_FILE);
        let db = rusqlite::Connection::open(db).unwrap();
        let count = db.query_row("SELECT count(*) FROM started_action_steps", [], |row| {
            row.get::<_, i64>(0)
        });
        count.unwrap()
    };
    // Two hold the two places until they are told to end, so the third waits.
    let over = fx.services.data_dir.join("over");
    let script = format!(
        "until [ -e {} ]; do sleep 0.05; done; echo '{{}}'",
        over.display()
    );
    install_echo(&fx, &script);
    connect_echo(&fx, true).await;
    let steps = json!([say("a", &[]), say("b", &[]), say("c", &[])]);
    fx.run_workflow("three", steps, Value::Null);
    wait_until(SOON, || started() == 2).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(started(), 2);
    assert_eq!(fx.states().await, ["running"; 3]);

    std::fs::write(over, "").unwrap();
    fx.until_states(&["done"; 3]).await;
    assert_eq!(started(), 3);
}

/// Stop is over when the action's program and its sandbox are gone, so a Retry right after it
/// never runs the action beside the one that was stopped.
#[tokio::test]
async fn a_stop_of_a_running_action_answers_when_it_is_gone_and_a_retry_runs_it_alone() {
    let fx = Fixture::new(20);
    fx.ended_turn();
    let dir = fx.services.data_dir.clone();
    let read = |file: &str| std::fs::read_to_string(dir.join(file)).unwrap_or_default();
    // Each run counts itself once, then leaves a mark for as long as it lives.
    let script = "printf x >> {dir}/ran; while printf x >> {dir}/alive; do sleep 0.02; done";
    install_echo(&fx, &script.replace("{dir}", &dir.display().to_string()));
    connect_echo(&fx, true).await;
    let steps = json!([say("post", &[]), say("after", &["post"])]);
    let run_id = fx.run_workflow("post", steps, Value::Null);
    wait_until(SOON, || read("alive").len() > 2).await;

    let (status, body) = fx.post(&format!("{run_id}/cancel")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["run"]["stopping"], false);
    assert_eq!(fx.states().await, ["cancelled", "waiting"]);
    // The stop has answered, so the action is gone: it leaves no mark any more.
    let marks = read("alive").len();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(read("alive").len(), marks);
    assert_eq!(read("ran").len(), 1);

    // Retry runs it again, and only that one runs.
    let (status, body) = fx.post(&format!("{run_id}/steps/post/retry")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    wait_until(SOON, || read("ran").len() == 2).await;
    let (status, body) = fx.post(&format!("{run_id}/cancel")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let marks = read("alive").len();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(read("alive").len(), marks);
    assert_eq!(read("ran").len(), 2);
}

#[tokio::test]
async fn an_action_step_takes_no_retry_and_only_what_it_knows() {
    let fx = Fixture::new(20);
    fx.ended_turn();
    install_echo(&fx, "cat");
    connect_echo(&fx, true).await;
    let refused = |name: &str, change: fn(&mut Value)| {
        let mut post = say("post", &[]);
        change(&mut post);
        fx.save_workflow(name, json!([post]));
        fx.refused("polvo", &fx.thread_id, json!({ "name": name }))
    };
    let message = refused("again", |post| post["retry"] = json!(1));
    assert!(
        message.contains("step post: an action step takes no `retry`"),
        "{message}"
    );
    let message = refused("unnamed", |post| post["with"]["action"] = json!("say"));
    assert!(
        message.contains("write it as `extension.action`"),
        "{message}"
    );
    let message = refused("more", |post| post["with"]["channel"] = json!("C1"));
    assert!(message.contains("unknown field `channel`"), "{message}");
    // What a run is started with has the limit of the file.
    fx.save_workflow("plain", json!([say("post", &[])]));
    let large = json!({ "name": "plain", "input": "x".repeat(64 * 1024) });
    let message = fx.refused("polvo", &fx.thread_id, large);
    assert_eq!(message, "the input of a run is larger than 64 KiB");
    assert!(fx.runs().await.is_empty());
}

#[tokio::test]
async fn an_action_that_answers_skip_skips_its_step_and_the_steps_behind_it() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    install_echo(&fx, r#"echo '{"skip": "Nobody was mentioned"}'"#);
    connect_echo(&fx, true).await;
    let steps = json!([say("post", &[]), step("after", "ada", "Go on.", &["post"])]);
    let run_id = fx.run_workflow("post", steps, Value::Null);

    fx.until_states(&["skipped", "skipped"]).await;
    assert_eq!(fx.runs().await[0]["state"], "done");
    // The reason is kept as what the step put out.
    let (output, error) = saved_step(&fx, &run_id, 0);
    assert_eq!(
        (output.as_deref(), error),
        (Some("Nobody was mentioned"), None)
    );
    // No teammate had a turn.
    assert_eq!(fx.storage.list_threads(&fx.space_id).unwrap().len(), 1);

    // The owner reads the reason on the card, and the chat in the message at the end. A step
    // that was skipped only because of another has none.
    let run = &fx.runs().await[0];
    assert_eq!(run["steps"][0]["skip_reason"], "Nobody was mentioned");
    assert!(run["steps"][1].get("skip_reason").is_none());
    wait_until(SOON, || fx.ends().len() == 1).await;
    assert_eq!(
        fx.ends()[0].text,
        "Workflow post: done\n\n- post: skipped: Nobody was mentioned\n- after: skipped"
    );
}

impl Fixture {
    async fn delete_chat(&self, chat: &ThreadId) -> (StatusCode, Value) {
        let uri = format!("/api/v1/spaces/{}/threads/{chat}", self.space_id);
        self.http("DELETE", &uri, None).await
    }

    /// Asserts that a workflow keeps the chat, and that the chat is still there.
    async fn is_kept_by_its_workflow(&self, chat: &ThreadId) {
        let (status, body) = self.delete_chat(chat).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert_eq!(body["error"]["code"], "workflow_run_active");
        let kept = self.storage.get_thread_snapshot(&self.space_id, chat);
        assert!(kept.is_ok());
    }

    /// Waits until the main chat was told the end of its run, and stops its answer.
    async fn is_free_after_the_end(&self) {
        wait_until(SOON, || self.ends().len() == 1).await;
        let chat = self
            .storage
            .get_thread_snapshot(&self.space_id, &self.thread_id);
        let answer = chat.unwrap().runs.last().unwrap().id.clone();
        for _ in 0..250 {
            let end = self.storage.get_run_end(&self.space_id, &answer);
            if end.unwrap().is_some() {
                return;
            }
            self.turns.runtime.cancel(&answer).await;
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the answer to the end of the run goes on");
    }
}

#[tokio::test]
async fn a_chat_stays_while_its_workflow_runs_and_goes_after_a_stop() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    let steps = json!([
        step("build", "ada", "Build it.", &[]),
        step("review", "ada", "Review it.", &["build"]),
    ]);
    let run_id = fx.run_workflow("pair", steps, Value::Null);
    fx.chat_of(0).await;
    fx.is_kept_by_its_workflow(&fx.thread_id).await;
    // Nothing was stopped by asking.
    assert_eq!(fx.states().await, ["running", "waiting"]);
    assert_eq!(fx.turns_at_work(), 1);
    // The workflow keeps no other chat.
    let other = fx
        .storage
        .create_thread(&fx.space_id, &"polvo".into(), "Other")
        .unwrap();
    let (status, body) = fx.delete_chat(&other.id).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");

    let (status, body) = fx.post(&format!("{run_id}/cancel")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    fx.is_free_after_the_end().await;
    let (status, body) = fx.delete_chat(&fx.thread_id).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_eq!(fx.turns_at_work(), 0);
}

#[tokio::test]
async fn a_chat_stays_while_its_workflow_waits_for_a_place() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    let full: Vec<Value> = (0..MAX_ACTIVE_TEAMMATE_TURNS)
        .map(|n| step(&format!("s{n}"), "ada", "Work.", &[]))
        .collect();
    fx.run_workflow("full", json!(full), Value::Null);
    wait_until(SOON, || fx.turns_at_work() == MAX_ACTIVE_TEAMMATE_TURNS).await;

    let other = fx
        .storage
        .create_thread(&fx.space_id, &"polvo".into(), "Other")
        .unwrap();
    let chats = fx.storage.list_threads(&fx.space_id).unwrap().len();
    fx.save_workflow("late", json!([step("build", "ada", "Build it.", &[])]));
    let input = json!({ "name": "late", "input": null });
    let started = fx.call(&fx.turns, "polvo", &other.id, "run_workflow", input);
    assert!(!started.is_error, "{:?}", started.output);
    fx.is_kept_by_its_workflow(&other.id).await;
    // It had no turn yet.
    assert_eq!(fx.storage.list_threads(&fx.space_id).unwrap().len(), chats);
}

#[tokio::test]
async fn a_workflow_that_ended_does_not_keep_its_chat() {
    for (agent, state) in [("ada", "done"), ("vero", "failed")] {
        let mut team = Team::new(0);
        team.failing.insert("vero");
        let fx = Fixture::with_runtime(Arc::new(team));
        fx.add_agent(agent, agent);
        fx.ended_turn();
        let steps = json!([step("build", agent, "Build it.", &[])]);
        fx.run_workflow("solo", steps, Value::Null);
        fx.until_states(&[state]).await;
        fx.is_free_after_the_end().await;
        let (status, body) = fx.delete_chat(&fx.thread_id).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{state}: {body}");
    }
}

#[tokio::test]
async fn a_workflow_that_a_restart_cut_off_keeps_its_chat_only_until_it_has_failed() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    let steps = json!([
        step("build", "ada", "Build it.", &[]),
        step("review", "ada", "Review it.", &["build"]),
    ]);
    fx.run_workflow("pair", steps, Value::Null);
    fx.chat_of(0).await;
    fx.is_kept_by_its_workflow(&fx.thread_id).await;

    // The server takes the run up again, finds the turn cut off, and the step has no retry.
    let _server = fx.restarted(Arc::new(ScriptedRuntime::new(0))).await;
    fx.until_states(&["failed", "waiting"]).await;
    fx.is_free_after_the_end().await;
    let (status, body) = fx.delete_chat(&fx.thread_id).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
}

#[tokio::test]
async fn a_workflow_that_starts_just_after_its_chat_was_deleted_starts_no_turn() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    let steps = json!([step("build", "ada", "Build it.", &[])]);
    let run_id = fx.run_workflow("solo", steps, Value::Null);
    fx.chat_of(0).await;
    let (status, body) = fx.post(&format!("{run_id}/cancel")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    fx.is_free_after_the_end().await;

    // The retry had found the run, and then the chat went before the engine started the step.
    let (status, body) = fx.delete_chat(&fx.thread_id).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let chats = fx.storage.list_threads(&fx.space_id).unwrap().len();
    let engine = fx.turns.workflows().unwrap();
    let id = sandcrab_workflow::RunId::new(run_id);
    let build = sandcrab_workflow::StepId::new("build");
    engine.retry(&id, &build).await.unwrap();
    let state = || engine.run(&id).unwrap().unwrap().state;
    wait_until(SOON, || state() == sandcrab_workflow::RunState::Failed).await;
    assert_eq!(fx.turns_at_work(), 0);
    assert_eq!(fx.storage.list_threads(&fx.space_id).unwrap().len(), chats);
}

#[tokio::test]
async fn a_stop_ends_the_turn_of_a_teammate_also_when_the_chat_is_gone() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    let steps = json!([step("build", "ada", "Build it.", &[])]);
    let run_id = fx.run_workflow("solo", steps, Value::Null);
    fx.chat_of(0).await;
    assert_eq!(fx.turns_at_work(), 1);
    // As a delete just after the stop was saved, and before the stop looks for the turn.
    let database = fx.services.data_dir.join("polvo.sqlite3");
    let conn = rusqlite::Connection::open(database).unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    let gone = conn.execute("DELETE FROM threads WHERE id = ?1", [&fx.thread_id]);
    assert_eq!(gone.unwrap(), 1);

    let engine = fx.turns.workflows().unwrap();
    let id = sandcrab_workflow::RunId::new(run_id);
    engine.cancel(&id).await.unwrap();
    assert_eq!(fx.turns_at_work(), 0);
}

impl Fixture {
    async fn delete_agent(&self, agent: &str) -> (StatusCode, Value) {
        let uri = format!("/api/v1/spaces/{}/agents/{agent}", self.space_id);
        self.http("DELETE", &uri, None).await
    }

    /// Asserts that a workflow of the chat keeps the agent, and that the agent is still there.
    async fn is_needed(&self, agent: &str, chat: &ThreadId) {
        let (status, body) = self.delete_agent(agent).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert_eq!(body["error"]["code"], "workflow_run_active");
        assert_eq!(body["error"]["thread_id"], chat.as_str());
        assert!(self.has_folder(agent));
    }

    fn has_folder(&self, agent: &str) -> bool {
        self.space_dir.join("agents").join(agent).is_dir()
    }

    /// Ada and Bo, and a chat of Ada, who may ask Bo.
    fn ada_who_asks_bo(&self) -> ThreadId {
        self.add_agent("ada", "Ada");
        self.add_agent("bo", "Bo");
        let file = self.space_dir.join("agents/ada/agent.yaml");
        let yaml = std::fs::read_to_string(&file).unwrap();
        let mut yaml: polvo::spaces::schema::AgentYaml = serde_yaml::from_str(&yaml).unwrap();
        yaml.delegates = vec!["bo".into()];
        std::fs::write(&file, serde_yaml::to_string(&yaml).unwrap()).unwrap();
        let chat = self
            .storage
            .create_thread(&self.space_id, &"ada".into(), "Ask Bo");
        chat.unwrap().id
    }

    /// Starts a run in the engine, past the checks of `run_workflow`: as a run that was checked
    /// before the agent was deleted and is saved after it.
    fn start_unchecked(&self, chat: &ThreadId, steps: Value) -> sandcrab_workflow::RunId {
        let workflow = serde_json::from_value(json!({ "name": "late", "steps": steps })).unwrap();
        let engine = self.turns.workflows().unwrap();
        let started = engine.start(workflow, Value::Null, Some(chat.to_string()));
        futures_util::FutureExt::now_or_never(started)
            .unwrap()
            .unwrap()
    }

    /// Waits until the run failed, and asserts that no teammate got a chat or a turn.
    async fn failed_before_a_turn(&self, run: &sandcrab_workflow::RunId, deleted: &str) {
        let engine = self.turns.workflows().unwrap();
        let chats = || self.storage.list_threads(&self.space_id).unwrap().len();
        let before = chats();
        let failed = || {
            let run = engine.run(run).unwrap().unwrap();
            run.state == sandcrab_workflow::RunState::Failed
        };
        wait_until(SOON, failed).await;
        let error = engine.run(run).unwrap().unwrap().steps[0].error.clone();
        assert_eq!(
            error.unwrap(),
            format!("this space has no agent `{deleted}`")
        );
        assert_eq!(chats(), before);
        assert_eq!(self.turns_at_work(), 0);
    }
}

#[tokio::test]
async fn an_agent_stays_while_a_running_workflow_has_a_step_for_it() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    fx.add_agent("bo", "Bo");
    fx.ended_turn();
    let steps = json!([
        step("build", "ada", "Build it.", &[]),
        step("review", "bo", "Review it.", &["build"]),
    ]);
    let run_id = fx.run_workflow("pair", steps, Value::Null);
    fx.chat_of(0).await;
    fx.is_needed("ada", &fx.thread_id).await;
    // Also for a step that has not started.
    fx.is_needed("bo", &fx.thread_id).await;

    let (status, body) = fx.post(&format!("{run_id}/cancel")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = fx.delete_agent("bo").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(!fx.has_folder("bo"));
}

#[tokio::test]
async fn a_step_of_a_run_that_starts_after_the_delete_gets_no_turn() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    let (status, body) = fx.delete_agent("ada").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let run = fx.start_unchecked(&fx.thread_id, json!([step("a", "ada", "Go.", &[])]));
    fx.failed_before_a_turn(&run, "ada").await;
}

#[tokio::test]
async fn a_run_from_a_chat_of_a_deleted_agent_gets_no_turn() {
    let fx = Fixture::new(60_000);
    let chat = fx.ada_who_asks_bo();
    let (status, body) = fx.delete_agent("ada").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let run = fx.start_unchecked(&chat, json!([step("a", "bo", "Go.", &[])]));
    fx.failed_before_a_turn(&run, "ada").await;
}

/// A turn of this try may have run before a restart, so a step that cannot look at its agent is
/// not tried again by itself.
#[tokio::test]
async fn a_step_that_cannot_look_for_its_agent_is_not_tried_again() {
    let fx = Fixture::new(60_000);
    let chat = fx.ada_who_asks_bo();
    let database = fx.services.data_dir.join("polvo.sqlite3");
    let conn = rusqlite::Connection::open(database).unwrap();
    conn.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
    let broken = "UPDATE threads SET agent_id = x'00' WHERE id = ?1";
    conn.execute(broken, [chat.as_str()]).unwrap();

    let run = fx.start_unchecked(&chat, json!([step("a", "bo", "Go.", &[])]));
    let engine = fx.turns.workflows().unwrap();
    let state = || engine.run(&run).unwrap().unwrap().state;
    wait_until(SOON, || state() == sandcrab_workflow::RunState::Failed).await;
    let error = engine.run(&run).unwrap().unwrap().steps[0].error.clone();
    let error = error.unwrap();
    assert!(error.contains(NOT_TRIED_AGAIN), "{error}");
}

/// The run is saved after the delete has looked, and its step starts before the folder is gone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_run_that_starts_during_the_delete_gets_no_turn() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    let folder = fx.space_dir.join("agents/ada");
    let run = fx
        .storage
        .unless_a_workflow_needs(&fx.space_id, &"ada".into(), || {
            let run = fx.start_unchecked(&fx.thread_id, json!([step("a", "ada", "Go.", &[])]));
            // Long enough for the step to get as far as it can.
            std::thread::sleep(Duration::from_millis(300));
            std::fs::remove_dir_all(&folder).unwrap();
            run
        });
    let run = run.unwrap().expect("no run needed the agent yet");
    fx.failed_before_a_turn(&run, "ada").await;
}

#[tokio::test]
async fn an_agent_is_not_taken_out_of_the_space_while_a_running_workflow_needs_it() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    fx.ended_turn();
    let other = json!({ "root_path": fx.tmp.path().join("other"), "title": "Other" });
    let (status, other) = fx.http("POST", "/api/v1/spaces", Some(other)).await;
    assert_eq!(status, StatusCode::OK, "{other}");
    let other = other["id"].as_str().unwrap();
    let agent = format!("/api/v1/spaces/{}/agents/ada", fx.space_id);
    let both = json!({ "space_ids": [fx.space_id, other] });
    let (status, body) = fx.http("PATCH", &agent, Some(both)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    fx.run_workflow("one", json!([step("a", "ada", "Go.", &[])]), Value::Null);

    let only_other = json!({ "space_ids": [other] });
    let (status, body) = fx.http("PATCH", &agent, Some(only_other)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "agent_busy");
    assert!(fx.has_folder("ada"));
}
