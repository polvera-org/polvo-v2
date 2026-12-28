mod support;

use std::sync::Arc;
use std::time::Duration;

use http::StatusCode;
use polvo::delegation::{MAX_ACTIVE_TEAMMATE_TURNS, deliver_results};
use polvo::runtime::ScriptedRuntime;
use polvo::runtime::tools::{ScopedToolExtras, ScopedToolOutcome, execute_scoped_tool_with};
use polvo::storage::Storage;
use polvo::turns::Turns;
use polvo::types::{
    GivenTask, MessageRecord, MessageRole, RunId, RunOutcome, RunState, ThreadId, ThreadInfo,
};
use polvo::workflows::TURN_HOOKS;
use serde_json::{Value, json};
use support::{Fixture, wait_until};

const SOON: Duration = Duration::from_secs(5);

/// A teammate's turn that the main agent started.
struct Given {
    thread_id: ThreadId,
    run_id: RunId,
}

impl Fixture {
    /// Queues a turn of the owner in a chat. Until it is ended, the chat is busy.
    fn queue_turn(&self, thread_id: &ThreadId, text: &str) -> RunId {
        let request = format!("req_{}", uuid::Uuid::new_v4().simple()).into();
        self.storage
            .enqueue_send(&self.space_id, "owner", &request, thread_id, text, "hash")
            .unwrap()
            .ack
            .run_id
    }

    fn end_turn(&self, thread_id: &ThreadId, run_id: &RunId) {
        self.storage
            .record_run_finished(
                &self.space_id,
                thread_id,
                run_id,
                RunOutcome::Succeeded,
                None,
            )
            .unwrap();
    }

    /// A turn of the main chat that has ended: the chat is free for results.
    fn ended_turn(&self) -> RunId {
        let run_id = self.queue_turn(&self.thread_id, "Go");
        self.end_turn(&self.thread_id, &run_id);
        run_id
    }

    /// Calls `delegate_task` as an agent does in a turn of a chat.
    fn call_tool(
        &self,
        caller: &str,
        (thread_id, run_id): (&ThreadId, &RunId),
        input: Value,
    ) -> ScopedToolOutcome {
        execute_scoped_tool_with(
            &self.space_id,
            &self.space_dir,
            &caller.into(),
            &self.services.wiki_index,
            "delegate_task",
            &input,
            ScopedToolExtras {
                storage: Some(&self.storage),
                thread_id: Some(thread_id),
                run_id: Some(run_id),
                delegate: Some(&self.turns.delegate()),
                ..Default::default()
            },
        )
    }

    /// The main agent delegates from a turn of the main chat.
    fn delegate(&self, turn: &RunId, agent: &str, task: &str) -> Given {
        let input = json!({ "agent": agent, "task": task });
        let outcome = self.call_tool("polvo", (&self.thread_id, turn), input);
        assert!(!outcome.is_error, "{:?}", outcome.output);
        assert_eq!(outcome.output["agent"], agent);
        Given {
            thread_id: outcome.output["thread_id"].as_str().unwrap().into(),
            run_id: outcome.output["run_id"].as_str().unwrap().into(),
        }
    }

    fn messages(&self, thread_id: &ThreadId) -> Vec<MessageRecord> {
        self.storage
            .get_thread_snapshot(&self.space_id, thread_id)
            .unwrap()
            .messages
    }

    /// What teammates brought to the main chat.
    fn results(&self) -> Vec<MessageRecord> {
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

    fn state_of(&self, given: &Given) -> RunState {
        let chat = self
            .storage
            .get_thread_snapshot(&self.space_id, &given.thread_id);
        let runs = chat.unwrap().runs;
        runs.iter().find(|r| r.id == given.run_id).unwrap().status
    }

    async fn ended(&self, given: &Given) {
        wait_until(SOON, || {
            !matches!(self.state_of(given), RunState::Queued | RunState::Running)
        })
        .await;
    }

    fn owed(&self) -> usize {
        self.storage
            .list_owed_results(&self.space_id)
            .unwrap()
            .len()
    }

    /// The same database after a stop of the server, as `main` opens it.
    fn restarted(&self) -> Turns {
        self.restarted_replying_after(20)
    }

    fn restarted_replying_after(&self, ms: u64) -> Turns {
        let storage = Storage::open(&self.services.data_dir.join("polvo.sqlite3")).unwrap();
        storage.mark_interrupted_on_startup().unwrap();
        let runtime = Arc::new(ScriptedRuntime::new(ms));
        Turns::new(storage, runtime, TURN_HOOKS, self.services.data_dir.clone())
    }
}

#[tokio::test]
async fn the_tool_returns_before_the_teammate_ends() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    let turn = fx.ended_turn();
    let task = format!(
        "Review the branch.\n{}The end.",
        "Check every screen. ".repeat(30)
    );
    let input = json!({ "agent": "ada", "task": task, "artifact": "wiki/reviews/x.md" });
    let outcome = fx.call_tool("polvo", (&fx.thread_id, &turn), input);
    assert!(!outcome.is_error, "{:?}", outcome.output);
    let given = Given {
        thread_id: outcome.output["thread_id"].as_str().unwrap().into(),
        run_id: outcome.output["run_id"].as_str().unwrap().into(),
    };
    assert!(matches!(
        fx.state_of(&given),
        RunState::Queued | RunState::Running
    ));
    assert!(fx.results().is_empty());

    // The teammate's chat is new, has the task's first line as its title and the whole task as
    // a message from the chat that gave it, not from the owner.
    let chat = fx
        .storage
        .get_thread_snapshot(&fx.space_id, &given.thread_id)
        .unwrap();
    assert_eq!(chat.thread.title, "Review the branch.");
    // The turn says which chat waits for it: the message that says so may be on an older page.
    let given_by = GivenTask {
        from_thread_id: fx.thread_id.clone(),
        workflow_step: false,
    };
    assert_eq!(chat.runs[0].task, Some(given_by));
    let message = &chat.messages[0];
    assert_eq!(message.role, MessageRole::Teammate);
    assert_eq!(message.from_thread_id.as_ref(), Some(&fx.thread_id));
    assert_eq!(message.step_outcome, None);
    assert!(
        message.text.starts_with("Review the branch.\n"),
        "{}",
        message.text
    );
    assert!(
        message
            .text
            .contains("The end.\n\nExpected artifact:\nwiki/reviews/x.md")
    );
    assert!(
        message
            .text
            .contains("This is an independent delegated conversation.")
    );

    // The web reads it for the card of the turn that delegated.
    let uri = format!(
        "/api/v1/spaces/{}/delegations?parent_thread_id={}",
        fx.space_id, fx.thread_id
    );
    let (status, body) = fx.http("GET", &uri, None).await;
    assert_eq!(status, StatusCode::OK);
    let listed = &body["delegations"];
    assert_eq!(listed.as_array().unwrap().len(), 1, "{body}");
    assert_eq!(listed[0]["run_id"], given.run_id.as_str());
    assert_eq!(listed[0]["thread_id"], given.thread_id.as_str());
    assert_eq!(listed[0]["agent_id"], "ada");
    assert_eq!(listed[0]["title"], "Review the branch.");
    assert_eq!(listed[0]["parent_run_id"], turn.as_str());
    assert!(listed[0].get("outcome").is_none(), "{body}");
    let other = format!(
        "/api/v1/spaces/{}/delegations?parent_thread_id=x",
        fx.space_id
    );
    assert_eq!(
        fx.http("GET", &other, None).await.1["delegations"],
        json!([])
    );

    // The overview shows the agent that waits for a teammate.
    let usage = fx.storage.get_space_usage_summary(&fx.space_id).unwrap();
    let waiting = &usage.waiting_agents;
    assert_eq!(waiting.len(), 1, "{waiting:?}");
    assert_eq!(waiting[0].agent_id, "polvo".into());
    assert_eq!(waiting[0].thread_id, fx.thread_id);
    assert_eq!(waiting[0].task, "Review the branch.");
    // And what the teammate works on: the start of its task.
    let active = &usage.active_agents;
    assert_eq!(active.len(), 1, "{active:?}");
    assert_eq!(active[0].agent_id, "ada".into());
    assert!(
        active[0].task.starts_with("Review the branch."),
        "{active:?}"
    );
}

#[tokio::test]
async fn the_result_arrives_as_the_teammates_message_and_starts_one_turn() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    let given = fx.delegate(&fx.ended_turn(), "ada", "Finish me");
    wait_until(SOON, || fx.results().len() == 1).await;

    // The chat shows the teammate's reply, from the teammate's chat, and no prompt.
    let result = &fx.results()[0];
    assert_eq!(result.from_thread_id.as_ref(), Some(&given.thread_id));
    assert_eq!(result.step_outcome, Some(RunOutcome::Succeeded));
    assert!(
        result.text.starts_with("Acknowledged: Finish me"),
        "{}",
        result.text
    );
    assert!(!result.text.contains("A teammate finished"));

    // The main agent gets the reply inside the prompt that says what to do with it.
    wait_until(SOON, || !fx.replies().is_empty()).await;
    let prompt = &fx.replies()[0];
    assert!(
        prompt.contains("A teammate finished a task you delegated."),
        "{prompt}"
    );
    assert!(
        prompt.contains("Teammate: ada\nTask: Finish me\nOutcome: succeeded\n"),
        "{prompt}"
    );
    assert!(prompt.contains("Do not present a failure as success."));

    // Once: the result of the main agent's own turn is nobody's, and nothing is owed.
    deliver_results(&fx.turns, &fx.space_id);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fx.results().len(), 1);
    assert_eq!(fx.replies().len(), 1);
    assert_eq!(fx.owed(), 0);
    assert!(
        fx.storage
            .get_space_usage_summary(&fx.space_id)
            .unwrap()
            .waiting_agents
            .is_empty()
    );
}

#[tokio::test]
async fn an_agent_delegates_in_its_turn_and_answers_the_result_in_the_next() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    let text = "delegate to ada: Review it";
    let request = "send-1".into();
    let queued = fx
        .storage
        .enqueue_send(&fx.space_id, "owner", &request, &fx.thread_id, text, "hash")
        .unwrap();
    let turn = queued.ack.run_id.clone();
    fx.turns
        .start(&fx.space_id, &fx.thread_id, text.to_string(), queued);

    // Three turns in a row: on a busy machine they take longer than one.
    wait_until(4 * SOON, || fx.replies().len() == 2).await;
    let listed = fx
        .storage
        .list_delegations(&fx.space_id, &fx.thread_id)
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].parent_run_id, turn);
    assert_eq!(listed[0].title, "Review it");
    assert_eq!(listed[0].outcome, Some(RunOutcome::Succeeded));
    let result = &fx.results()[0];
    assert_eq!(result.from_thread_id.as_ref(), Some(&listed[0].thread_id));
    // The result came in a turn of its own, after the one that delegated.
    assert_ne!(result.run_id.as_ref(), Some(&turn));
}

#[tokio::test]
async fn a_busy_chat_gets_the_result_when_its_turn_ends() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    let turn = fx.queue_turn(&fx.thread_id, "A long turn");
    let given = fx.delegate(&turn, "ada", "Finish me");
    fx.ended(&given).await;
    deliver_results(&fx.turns, &fx.space_id);
    assert!(fx.results().is_empty());
    assert_eq!(fx.owed(), 1);

    fx.end_turn(&fx.thread_id, &turn);
    deliver_results(&fx.turns, &fx.space_id);
    wait_until(SOON, || fx.results().len() == 1).await;
    assert_eq!(fx.owed(), 0);
}

#[tokio::test]
async fn two_results_start_two_turns_in_the_order_the_teammates_ended() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    fx.add_agent("ben", "Ben");
    let turn = fx.queue_turn(&fx.thread_id, "A long turn");
    let first = fx.delegate(&turn, "ada", "First");
    fx.ended(&first).await;
    let second = fx.delegate(&turn, "ben", "Second");
    fx.ended(&second).await;

    // The end of the first result's turn delivers the second.
    fx.end_turn(&fx.thread_id, &turn);
    deliver_results(&fx.turns, &fx.space_id);
    wait_until(SOON, || fx.replies().len() == 2).await;
    let results = fx.results();
    let from: Vec<_> = results
        .iter()
        .map(|m| m.from_thread_id.clone().unwrap())
        .collect();
    assert_eq!(from, [first.thread_id, second.thread_id]);
    assert_ne!(results[0].run_id, results[1].run_id);
    let replies = fx.replies();
    assert!(replies[0].contains("Task: First"), "{replies:?}");
    assert!(replies[1].contains("Task: Second"), "{replies:?}");
}

#[tokio::test]
async fn a_restart_before_the_result_was_delivered_delivers_it_once() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    // The parent's turn was still running when the server stopped.
    let turn = fx.queue_turn(&fx.thread_id, "A long turn");
    let given = fx.delegate(&turn, "ada", "Finish me");
    fx.ended(&given).await;
    assert!(fx.results().is_empty());

    let turns = fx.restarted();
    deliver_results(&turns, &fx.space_id);
    deliver_results(&turns, &fx.space_id);
    wait_until(SOON, || fx.replies().len() == 1).await;
    assert_eq!(fx.results().len(), 1);
    assert_eq!(fx.results()[0].step_outcome, Some(RunOutcome::Succeeded));

    // A stop between the message and the mark: the next start sends no second message.
    let db = rusqlite::Connection::open(fx.services.data_dir.join("polvo.sqlite3")).unwrap();
    db.execute("UPDATE runs SET result_delivered_at = NULL", [])
        .unwrap();
    assert_eq!(fx.owed(), 1);
    deliver_results(&fx.restarted(), &fx.space_id);
    assert_eq!(fx.owed(), 0);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fx.results().len(), 1);
    assert_eq!(fx.replies().len(), 1);
}

#[tokio::test]
async fn a_restart_between_a_message_and_its_mark_still_delivers_the_later_results() {
    let fx = Fixture::new(20);
    for (id, name) in [("ada", "Ada"), ("ben", "Ben"), ("cy", "Cy")] {
        fx.add_agent(id, name);
    }
    let turn = fx.queue_turn(&fx.thread_id, "A long turn");
    let mut given = Vec::new();
    for (agent, task) in [("ada", "First"), ("ben", "Second"), ("cy", "Third")] {
        given.push(fx.delegate(&turn, agent, task));
        fx.ended(&given[given.len() - 1]).await;
    }

    // The first result's message is stored and its turn runs when the server stops, before the mark.
    deliver_results(&fx.restarted_replying_after(60_000), &fx.space_id);
    assert_eq!((fx.results().len(), fx.owed()), (1, 2));
    let db = rusqlite::Connection::open(fx.services.data_dir.join("polvo.sqlite3")).unwrap();
    let first = given[0].run_id.as_str();
    db.execute(
        "UPDATE runs SET result_delivered_at = NULL WHERE id = ?1",
        [first],
    )
    .unwrap();
    assert_eq!(fx.owed(), 3);

    // The first one sends no second message and starts no turn, and the chat is free for the rest.
    deliver_results(&fx.restarted(), &fx.space_id);
    wait_until(SOON, || fx.replies().len() == 2).await;
    assert_eq!(fx.owed(), 0);
    let from: Vec<_> = fx.results().into_iter().map(|m| m.from_thread_id).collect();
    let expected: Vec<_> = given.into_iter().map(|g| Some(g.thread_id)).collect();
    assert_eq!(from, expected);
    let replies = fx.replies();
    assert!(replies[0].contains("Task: Second"), "{replies:?}");
    assert!(replies[1].contains("Task: Third"), "{replies:?}");
}

/// A server that is stopped when the test ends, however it ends.
struct Server(std::process::Child);

impl Drop for Server {
    fn drop(&mut self) {
        _ = self.0.kill();
        _ = self.0.wait();
    }
}

#[tokio::test]
async fn a_start_of_the_server_delivers_the_results_that_are_owed() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    // The parent's turn was still running when the server stopped.
    let turn = fx.queue_turn(&fx.thread_id, "A long turn");
    let given = fx.delegate(&turn, "ada", "Finish me");
    fx.ended(&given).await;
    assert_eq!(fx.owed(), 1);

    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = free.local_addr().unwrap().port();
    drop(free);
    let server = std::process::Command::new(env!("CARGO_BIN_EXE_polvo"))
        .args(["serve", "--no-open", "--runtime", "scripted"])
        .args(["--port", &port.to_string(), "--data-dir"])
        .arg(&fx.services.data_dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let server = Server(server);
    wait_until(4 * SOON, || fx.replies().len() == 1).await;
    drop(server);
    assert_eq!(fx.owed(), 0);
    let results = fx.results();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].from_thread_id.as_ref(), Some(&given.thread_id));
    assert!(fx.replies()[0].contains("Task: Finish me"));
}

#[tokio::test]
async fn a_teammate_that_a_restart_cut_off_is_delivered_as_interrupted() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    let given = fx.delegate(&fx.ended_turn(), "ada", "Finish me");
    wait_until(SOON, || fx.state_of(&given) == RunState::Running).await;

    deliver_results(&fx.restarted(), &fx.space_id);
    wait_until(SOON, || fx.replies().len() == 1).await;
    let result = &fx.results()[0];
    assert_eq!(result.step_outcome, Some(RunOutcome::Interrupted));
    assert_eq!(result.from_thread_id.as_ref(), Some(&given.thread_id));
    assert_eq!(
        result.text,
        "Error (server_restarted): Server restarted while run was active"
    );
    assert!(fx.replies()[0].contains("Outcome: interrupted"));
}

#[tokio::test]
async fn a_stopped_teammate_is_delivered_as_cancelled() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    let given = fx.delegate(&fx.ended_turn(), "ada", "Finish me");
    wait_until(SOON, || fx.state_of(&given) == RunState::Running).await;
    fx.turns.runtime.cancel(&given.run_id).await;

    wait_until(SOON, || fx.results().len() == 1).await;
    let result = &fx.results()[0];
    assert_eq!(result.step_outcome, Some(RunOutcome::Cancelled));
    assert_eq!(result.text, "Stopped before it replied.");
}

/// A teammate whose turns fail before they say anything, as one without a model account does.
struct FailingRuntime;

#[async_trait::async_trait]
impl polvo::runtime::Runtime for FailingRuntime {
    async fn run_turn(
        &self,
        _req: polvo::runtime::TurnRequest,
        sink: tokio::sync::mpsc::Sender<polvo::runtime::RuntimeEvent>,
    ) {
        let _ = sink.send(polvo::runtime::RuntimeEvent::RunStarted).await;
        let failed = polvo::runtime::RuntimeEvent::RunFinished {
            outcome: RunOutcome::Failed,
            error: Some(polvo::types::RunError {
                code: "no_account".to_string(),
                message: "No account can run this model".to_string(),
            }),
        };
        let _ = sink.send(failed).await;
    }

    async fn cancel(&self, _run_id: &RunId) {}
}

#[tokio::test]
async fn a_failed_teammate_says_why() {
    let fx = Fixture::with_runtime(Arc::new(FailingRuntime));
    fx.add_agent("vero", "Vero");
    fx.delegate(&fx.ended_turn(), "vero", "Review the branch.");
    wait_until(SOON, || fx.results().len() == 1).await;
    let result = &fx.results()[0];
    assert_eq!(result.step_outcome, Some(RunOutcome::Failed));
    assert_eq!(
        result.text,
        "Error (no_account): No account can run this model"
    );
}

#[tokio::test]
async fn only_the_main_agent_delegates_and_only_to_its_delegates() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    fx.add_agent("ben", "Ben");
    let uri = format!("/api/v1/spaces/{}/agents/polvo", fx.space_id);
    let (status, body) = fx
        .http("PATCH", &uri, Some(json!({ "delegates": ["ada"] })))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let chats = fx.storage.list_threads(&fx.space_id).unwrap().len();
    let turn = fx.ended_turn();
    let here = (&fx.thread_id, &turn);
    let refused = |caller: &str, input: Value| {
        let outcome = fx.call_tool(caller, here, input);
        assert!(outcome.is_error, "{:?}", outcome.output);
        let message = outcome.output["message"].as_str().unwrap().to_string();
        (
            outcome.output["error"].as_str().unwrap().to_string(),
            message,
        )
    };

    let (code, message) = refused("polvo", json!({ "agent": "ben", "task": "Work" }));
    assert_eq!(code, "delegation_refused");
    assert_eq!(message, "agent `polvo` cannot delegate to `ben`");
    let (_, message) = refused("polvo", json!({ "agent": "ghost", "task": "Work" }));
    assert_eq!(message, "missing agent `ghost`");
    let (code, _) = refused("ada", json!({ "agent": "ada", "task": "Work" }));
    assert_eq!(code, "main_agent_required");
    let (code, _) = refused("polvo", json!({ "agent": "ada" }));
    assert_eq!(code, "invalid_delegation");

    // A refusal writes nothing.
    assert_eq!(fx.storage.list_threads(&fx.space_id).unwrap().len(), chats);
    assert!(
        fx.storage
            .list_delegations(&fx.space_id, &fx.thread_id)
            .unwrap()
            .is_empty()
    );

    // The main agent may give itself a task.
    for agent in ["ada", "polvo"] {
        fx.delegate(&turn, agent, "Work");
    }
}

#[tokio::test]
async fn a_chat_that_was_given_a_task_cannot_delegate() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    let given = fx.delegate(&fx.ended_turn(), "polvo", "Split this work");
    let input = json!({ "agent": "ada", "task": "A part" });
    let outcome = fx.call_tool("polvo", (&given.thread_id, &given.run_id), input);
    assert!(outcome.is_error);
    assert_eq!(
        outcome.output["message"],
        "a chat that was given a task cannot delegate"
    );
    let from_child = fx.storage.list_delegations(&fx.space_id, &given.thread_id);
    assert!(from_child.unwrap().is_empty());
}

#[tokio::test]
async fn one_teammate_more_than_the_limit_is_refused_until_one_ends() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    let turn = fx.ended_turn();
    let working: Vec<Given> = (0..MAX_ACTIVE_TEAMMATE_TURNS)
        .map(|n| fx.delegate(&turn, "ada", &format!("Task {n}")))
        .collect();
    let chats = fx.storage.list_threads(&fx.space_id).unwrap().len();
    let one_more = || {
        fx.call_tool(
            "polvo",
            (&fx.thread_id, &turn),
            json!({ "agent": "ada", "task": "One more" }),
        )
    };
    let refusal = "5 teammates are working in this space. Delegate this later.";
    let refused = one_more();
    assert!(refused.is_error);
    assert_eq!(refused.output["message"], refusal);

    // The limit is the space's: another chat, with no teammate of its own, is told the same.
    let side = fx
        .storage
        .create_thread(&fx.space_id, &"polvo".into(), "Side")
        .unwrap()
        .id;
    let side_turn = fx.queue_turn(&side, "Go");
    let input = json!({ "agent": "ada", "task": "From the side" });
    let refused = fx.call_tool("polvo", (&side, &side_turn), input);
    assert!(refused.is_error);
    assert_eq!(refused.output["message"], refusal);
    let chats = chats + 1;
    assert_eq!(fx.storage.list_threads(&fx.space_id).unwrap().len(), chats);

    wait_until(SOON, || fx.state_of(&working[0]) == RunState::Running).await;
    fx.turns.runtime.cancel(&working[0].run_id).await;
    fx.ended(&working[0]).await;
    assert!(!one_more().is_error);
}

#[tokio::test]
async fn the_result_for_a_deleted_chat_is_dropped() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    let side = fx
        .storage
        .create_thread(&fx.space_id, &"polvo".into(), "Side")
        .unwrap()
        .id;
    let turn = fx.queue_turn(&side, "Go");
    fx.end_turn(&side, &turn);
    let outcome = fx.call_tool(
        "polvo",
        (&side, &turn),
        json!({ "agent": "ada", "task": "Work" }),
    );
    let given = Given {
        thread_id: outcome.output["thread_id"].as_str().unwrap().into(),
        run_id: outcome.output["run_id"].as_str().unwrap().into(),
    };
    let task = || {
        let chat = fx
            .storage
            .get_thread_snapshot(&fx.space_id, &given.thread_id);
        chat.unwrap().runs[0].task.clone()
    };
    assert!(task().is_some());
    fx.storage.delete_thread(&fx.space_id, &side).unwrap();
    // Nobody waits for the turn any more.
    assert_eq!(task(), None);

    wait_until(SOON, || fx.state_of(&given) == RunState::Running).await;
    fx.turns.runtime.cancel(&given.run_id).await;
    fx.ended(&given).await;
    wait_until(SOON, || fx.owed() == 0).await;
    // The teammate's chat stays, and nobody got a message.
    assert_eq!(fx.messages(&given.thread_id).len(), 1);
    assert!(fx.results().is_empty());
}

#[tokio::test]
async fn two_servers_in_one_process_run_their_own_teammates() {
    let slow = Fixture::new(60_000);
    let fast = Fixture::new(0);
    let delegate = |fx: &Fixture| {
        fx.add_agent("ada", "Ada");
        fx.delegate(&fx.ended_turn(), "ada", "Work")
    };
    let slow_given = delegate(&slow);
    delegate(&fast);
    wait_until(SOON, || fast.results().len() == 1).await;
    assert!(slow.results().is_empty());
    assert!(matches!(
        slow.state_of(&slow_given),
        RunState::Queued | RunState::Running
    ));
}

#[tokio::test]
async fn a_chat_that_a_teammate_started_is_marked_and_the_owners_chats_are_not() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    let direct = fx
        .storage
        .create_thread(&fx.space_id, &"ada".into(), "Ask Ada")
        .unwrap();
    fx.queue_turn(&direct.id, "A question of the owner");
    let given = fx.delegate(&fx.ended_turn(), "ada", "Finish me");
    // The result is a teammate's message in the main chat, but not its first one.
    wait_until(SOON, || fx.results().len() == 1).await;

    let delegated = |threads: Vec<ThreadInfo>| {
        let mut ids: Vec<ThreadId> = threads
            .into_iter()
            .filter(|t| t.delegated)
            .map(|t| t.id)
            .collect();
        ids.sort();
        ids
    };
    let listed = fx.storage.list_threads(&fx.space_id).unwrap();
    assert_eq!(listed.len(), 3);
    assert_eq!(delegated(listed), vec![given.thread_id.clone()]);
    let space = fx.storage.list_spaces().unwrap();
    let space = space.into_iter().find(|s| s.id == fx.space_id).unwrap();
    assert_eq!(delegated(space.threads), vec![given.thread_id.clone()]);
    let snapshot = |id| fx.storage.get_thread_snapshot(&fx.space_id, id).unwrap();
    assert!(snapshot(&given.thread_id).thread.delegated);
    assert!(!snapshot(&direct.id).thread.delegated);
    assert!(!snapshot(&fx.thread_id).thread.delegated);
    for chat in [&direct.id, &fx.thread_id] {
        assert!(snapshot(chat).runs.iter().all(|run| run.task.is_none()));
    }
}

/// Until v0.1.7 a plan sent the task of a step as a message of the owner, and `commands` kept
/// who sent it. Opening such a database makes the task a teammate's message.
#[test]
fn the_chat_of_an_old_plan_step_is_marked_when_its_database_is_opened() {
    let dir = tempfile::TempDir::new().unwrap();
    let db = dir.path().join("polvo.sqlite");
    let (space_id, step, parent) = {
        let store = Storage::open(&db).unwrap();
        let (space, _) = store
            .register_or_open_space(
                "/tmp/old-plan",
                "portable-old-plan",
                "old",
                &"polvo".into(),
                "",
            )
            .unwrap();
        let polvo = ("polvo".into(), "Polvo".to_string());
        store.sync_space_agents(&space.id, &[polvo]).unwrap();
        let thread = |title| {
            store
                .create_thread(&space.id, &"polvo".into(), title)
                .unwrap()
                .id
        };
        let (step, parent) = (thread("delegate · Fix it"), thread("Ask Polvo"));
        // What the plan engine did: the task to the step's chat, the result to the chat that asked.
        let plan = "plan:plan_1";
        let send = |request: &str, thread_id| {
            store
                .enqueue_send(&space.id, plan, &request.into(), thread_id, "text", "hash")
                .unwrap()
                .ack
                .run_id
        };
        let owner = store
            .enqueue_send(&space.id, "owner", &"r1".into(), &parent, "Go", "hash")
            .unwrap();
        store
            .record_run_finished(
                &space.id,
                &parent,
                &owner.ack.run_id,
                RunOutcome::Succeeded,
                None,
            )
            .unwrap();
        send("plan:attempt_1", &step);
        send("plan-resume:attempt_1", &parent);
        (space.id, step, parent)
    };
    {
        let conn = rusqlite::Connection::open(&db).unwrap();
        let roles: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM messages WHERE role = 'user'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(roles, 3);
        conn.execute(
            "DELETE FROM schema_migrations
             WHERE name = '202612231030_tasks_of_old_plans_are_a_teammates_message'",
            [],
        )
        .unwrap();
    }

    let store = Storage::open(&db).unwrap();
    let delegated = |id| {
        store
            .get_thread_snapshot(&space_id, id)
            .unwrap()
            .thread
            .delegated
    };
    assert!(delegated(&step));
    assert!(!delegated(&parent));
    // Only the task changed: the result in the chat that asked is as it was.
    let parent_roles: Vec<MessageRole> = store
        .get_thread_snapshot(&space_id, &parent)
        .unwrap()
        .messages
        .into_iter()
        .map(|m| m.role)
        .collect();
    assert_eq!(parent_roles, vec![MessageRole::User, MessageRole::User]);
}

#[tokio::test]
async fn what_the_owner_queued_goes_before_a_teammates_result() {
    let fx = Fixture::new(20);
    fx.add_agent("ada", "Ada");
    let turn = fx.queue_turn(&fx.thread_id, "A long turn");
    let given = fx.delegate(&turn, "ada", "Finish me");
    fx.ended(&given).await;
    fx.storage
        .queue_message(&fx.space_id, &fx.thread_id, Some("Wait, one more thing"))
        .unwrap();

    // The end of the parent's turn: the owner's words start the next turn, and the result the
    // one after.
    fx.end_turn(&fx.thread_id, &turn);
    let ended = polvo::turns::FinishedTurn {
        space_id: fx.space_id.clone(),
        thread_id: fx.thread_id.clone(),
        run_id: turn,
        outcome: RunOutcome::Succeeded,
    };
    (TURN_HOOKS.after_turn)(fx.turns.clone(), ended).await;
    wait_until(SOON, || fx.replies().len() == 2).await;
    let replies = fx.replies();
    assert!(replies[0].contains("Wait, one more thing"), "{replies:?}");
    assert!(replies[1].contains("Task: Finish me"), "{replies:?}");
}
