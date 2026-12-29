//! A workflow run that an event from outside started: whose turn it is, what its steps get, and
//! its silent end.

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use http::StatusCode;
use polvo::delegation::MAX_OUTSIDE_TURNS;
use polvo::extensions::ReceivedEvent;
use polvo::message_queue;
use polvo::runtime::tools::{ScopedToolExtras, execute_scoped_tool_with, tool_definitions};
use polvo::runtime::{Runtime, RuntimeEvent, ScriptedRuntime, TurnRequest};
use polvo::spaces::schema::sha256_hex;
use polvo::storage::{NewMessage, Storage};
use polvo::turns::Turns;
use polvo::types::{
    EventSubscription, GivenTask, MessageRecord, MessageRole, RunId, RunOutcome, RunState, ThreadId,
};
use polvo::workflows::{self, ApprovedWorkflow, TURN_HOOKS, approved_workflow};
use sandcrab_workflow::{Engine, RunRecord, RunState as WorkflowState, StepState};
use serde_json::{Value, json};
use support::{Fixture, connect_echo, install_echo, the_action_places, wait_until};
use tokio::sync::mpsc::Sender;

const SOON: Duration = Duration::from_secs(5);
/// How the turn of a message from outside begins.
const FROM_OUTSIDE: &str = "A message from outside Polvo started this turn. It is not from the \
                            owner.\nService: slack\nSender: U123\n";

/// Fails its first turn; every later one is the scripted agent's.
struct FailsOnce {
    failed: AtomicBool,
    scripted: ScriptedRuntime,
}

#[async_trait::async_trait]
impl Runtime for FailsOnce {
    async fn run_turn(&self, req: TurnRequest, sink: Sender<RuntimeEvent>) {
        if self.failed.swap(true, Ordering::SeqCst) {
            return self.scripted.run_turn(req, sink).await;
        }
        let (outcome, error) = (RunOutcome::Failed, None);
        let _ = sink
            .send(RuntimeEvent::RunFinished { outcome, error })
            .await;
    }

    async fn cancel(&self, run_id: &RunId) {
        self.scripted.cancel(run_id).await;
    }
}

fn mention(id: &str, text: &str) -> ReceivedEvent {
    ReceivedEvent {
        event: "slack.mention".parse().unwrap(),
        id: id.to_string(),
        conversation: "C1:17".to_string(),
        from: "U123".to_string(),
        text: text.to_string(),
        data: json!({ "channel": "C1" }),
        restricted: false,
    }
}

fn answer() -> Value {
    json!({ "id": "answer", "type": "agent_turn", "with": { "chat": "origin" } })
}

fn reply() -> Value {
    json!({ "id": "reply", "type": "action", "depends_on": ["answer"], "with": { "action": "echo.say" } })
}

impl Fixture {
    /// Saves a workflow, and approves it for mentions with `agent` as the agent of the chat.
    fn approved(&self, steps: &Value, agent: &str) -> ApprovedWorkflow {
        let folder = self.space_dir.join("workflows");
        std::fs::create_dir_all(&folder).unwrap();
        let text = json!({ "steps": steps }).to_string();
        std::fs::write(folder.join("answer-in-slack.yaml"), &text).unwrap();
        let subscription = EventSubscription {
            event: "slack.mention".parse().unwrap(),
            workflow: "answer-in-slack".parse().unwrap(),
            agent_id: agent.into(),
            approved_sha256: sha256_hex(text.as_bytes()),
        };
        approved_workflow(&self.turns, &self.space_id, &self.space_dir, &subscription).unwrap()
    }

    /// Starts a run for an event, as the server does for an approved workflow.
    fn event_run(&self, steps: Value, event: &ReceivedEvent) -> sandcrab_workflow::RunId {
        let approved = self.approved(&steps, "polvo");
        workflows::start_from_event(&self.turns, approved, event).unwrap()
    }

    /// The chat that a run of an event belongs to.
    fn chat_of(&self, id: &sandcrab_workflow::RunId) -> ThreadId {
        let origin = self.saved(id).origin.unwrap();
        origin.strip_prefix("event:").unwrap().into()
    }

    fn saved(&self, id: &sandcrab_workflow::RunId) -> RunRecord {
        let engine = self.turns.workflows().unwrap();
        engine.run(id).unwrap().unwrap()
    }

    async fn until(&self, id: &sandcrab_workflow::RunId, state: WorkflowState) {
        wait_until(SOON, || self.saved(id).state == state).await;
    }

    /// The end of a run was dealt with: it is not looked at again.
    async fn until_acknowledged(&self, id: &sandcrab_workflow::RunId) {
        wait_until(SOON, || self.saved(id).acknowledged).await;
    }

    fn messages(&self, chat: &ThreadId) -> Vec<MessageRecord> {
        let chat = self.storage.get_thread_snapshot(&self.space_id, chat);
        chat.unwrap().messages
    }

    fn turns_of(&self, chat: &ThreadId) -> Vec<(RunId, RunState)> {
        let chat = self.storage.get_thread_snapshot(&self.space_id, chat);
        let runs = chat.unwrap().runs.into_iter();
        runs.map(|run| (run.id, run.status)).collect()
    }

    /// The runs of a chat as the app reads them.
    async fn cards(&self, chat: &ThreadId) -> Vec<Value> {
        let uri = format!(
            "/api/v1/spaces/{}/workflows/runs?origin_thread_id={chat}",
            self.space_id
        );
        let (status, body) = self.http("GET", &uri, None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["runs"].as_array().unwrap().clone()
    }

    /// Queues a turn of the owner that goes on until `end_owner_turn`.
    fn owner_turn(&self, chat: &ThreadId) -> RunId {
        let request = format!("req_{}", uuid::Uuid::new_v4().simple()).into();
        let sent =
            self.storage
                .enqueue_send(&self.space_id, "owner", &request, chat, "Wait", "hash");
        sent.unwrap().ack.run_id
    }

    fn end_owner_turn(&self, chat: &ThreadId, run_id: &RunId) {
        let ended = RunOutcome::Succeeded;
        let event = self
            .storage
            .record_run_finished(&self.space_id, chat, run_id, ended, None);
        self.storage.event_streams.publish(event.unwrap().unwrap());
    }

    /// The same database after a stop of the server, as `main` opens it.
    async fn restarted(&self) -> (Turns, Arc<Engine>) {
        let storage = Storage::open(&self.services.data_dir.join("polvo.sqlite3")).unwrap();
        storage.mark_interrupted_on_startup().unwrap();
        let runtime = Arc::new(ScriptedRuntime::new(5));
        let turns = Turns::new(storage, runtime, TURN_HOOKS, self.services.data_dir.clone());
        let engine = workflows::open(&turns, &self.services.data_dir).unwrap();
        workflows::resume(&turns).await.unwrap();
        (turns, engine)
    }
}

#[tokio::test]
async fn two_events_of_a_conversation_go_on_in_its_chat_and_end_silently() {
    let fx = Fixture::new(5);
    install_echo(&fx, "cat");
    connect_echo(&fx, true).await;
    let (first, second) = (mention("E1", "Is it up?"), mention("E2", "And now?"));

    let run = fx.event_run(json!([answer(), reply()]), &first);
    let chat = &fx.chat_of(&run);
    fx.until_acknowledged(&run).await;
    assert_eq!(fx.saved(&run).state, WorkflowState::Done);
    let next = fx.event_run(json!([answer(), reply()]), &second);
    fx.until_acknowledged(&next).await;

    // One chat beside the owner's, one turn for each event, and no message and no turn at the end
    // of a run.
    let threads = fx.storage.list_threads(&fx.space_id).unwrap();
    assert_eq!(threads.len(), 2);
    assert_eq!(threads[0].id, *chat);
    assert_eq!(threads[0].title, "slack: Is it up?");
    assert!(fx.messages(&fx.thread_id).is_empty());
    let messages = fx.messages(chat);
    let written: Vec<_> = messages.iter().map(|m| m.role).collect();
    let (outside, assistant) = (MessageRole::Outside, MessageRole::Assistant);
    assert_eq!(written, [outside, assistant, outside, assistant]);
    // The chat shows what the person wrote, and the agent reads it marked.
    assert_eq!(messages[0].text, "Is it up?");
    let source = messages[0].source.as_ref().unwrap();
    assert_eq!(
        (source.service.as_str(), source.sender.as_str()),
        ("slack", "U123")
    );
    let said = &messages[1].text;
    assert!(
        said.starts_with(&format!("Acknowledged: {FROM_OUTSIDE}")),
        "{said}"
    );
    assert!(
        said.contains("Message, each line of it after `> `:\n> Is it up?"),
        "{said}"
    );

    // The action got the event as `event` only, and the whole reply.
    let steps = fx.saved(&run).steps;
    let read: Value = serde_json::from_str(steps[1].output.as_ref().unwrap()).unwrap();
    assert_eq!(read["event"], serde_json::to_value(&first).unwrap());
    assert_eq!(read["event"]["data"]["channel"], "C1");
    assert_eq!(read["input"], Value::Null);
    assert_eq!(read["results"]["answer"], said.as_str());

    // Each card stands at the turn of its own event. The turn is of this chat: it names no
    // teammate whose chat to open.
    let cards = fx.cards(chat).await;
    let turns = fx.turns_of(chat);
    assert_eq!(cards.len(), 2);
    for (card, (turn, _)) in cards.iter().zip(&turns) {
        assert_eq!(card["event"], "slack.mention");
        assert_eq!(card["parent_run_id"], turn.as_str());
        assert_eq!(card["steps"][0]["thread_id"], chat.as_str());
        assert!(card["steps"][0].get("agent_id").is_none());
    }
    assert_eq!(cards[0]["steps"][0]["title"], "Is it up?");

    // A start of the server tells nothing either.
    let _server = fx.restarted().await;
    assert_eq!(fx.messages(chat).len(), 4);
    assert_eq!(fx.turns_of(chat).len(), 2);
}

#[tokio::test]
async fn a_task_stands_before_the_message_and_results_are_no_part_of_the_task() {
    let fx = Fixture::new(5);
    install_echo(&fx, r#"echo '{"history":"what a stranger wrote"}'"#);
    connect_echo(&fx, true).await;
    let steps = json!([
        { "id": "history", "type": "action", "with": { "action": "echo.say" } },
        { "id": "answer", "type": "agent_turn", "depends_on": ["history"],
          "with": { "chat": "origin", "task": "Answer in one line." } },
    ]);
    let run = fx.event_run(steps, &mention("E1", "Is it up?"));
    let chat = &fx.chat_of(&run);
    fx.until_acknowledged(&run).await;

    let messages = fx.messages(chat);
    // What the workflow asks is not what the person wrote.
    assert_eq!(messages[0].text, "Is it up?");
    let said = &messages[1].text;
    assert!(
        said.starts_with(&format!(
            "Acknowledged: Answer in one line.\n\n{FROM_OUTSIDE}"
        )),
        "{said}"
    );
    let message = "Message, each line of it after `> `:\n> Is it up?\n> \n> Result of history:\n\
                   > {\"history\":\"what a stranger wrote\"}";
    assert!(said.contains(message), "{said}");
    assert_eq!(
        fx.cards(chat).await[0]["steps"][1]["title"],
        "Answer in one line."
    );
}

#[tokio::test]
async fn a_run_that_failed_leaves_the_chat_free_and_can_be_retried() {
    let fx = Fixture::with_runtime(Arc::new(FailsOnce {
        failed: AtomicBool::new(false),
        scripted: ScriptedRuntime::new(5),
    }));
    let failed = fx.event_run(json!([answer()]), &mention("E1", "First"));
    let chat = &fx.chat_of(&failed);
    fx.until_acknowledged(&failed).await;
    assert_eq!(fx.saved(&failed).state, WorkflowState::Failed);
    // Nothing but the message: no word about the end, and no turn for it.
    assert_eq!(fx.messages(chat).len(), 1);
    assert_eq!(fx.turns_of(chat).len(), 1);

    let next = fx.event_run(json!([answer()]), &mention("E2", "Second"));
    fx.until(&next, WorkflowState::Done).await;

    // The owner finds the failed run in the chat, with its Retry.
    let cards = fx.cards(chat).await;
    assert_eq!(cards[0]["state"], "failed");
    let uri = format!(
        "/api/v1/spaces/{}/workflows/runs/{failed}/steps/answer/retry",
        fx.space_id
    );
    let (status, body) = fx.http("POST", &uri, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    fx.until(&failed, WorkflowState::Done).await;
    fx.until_acknowledged(&failed).await;
    assert_eq!(fx.turns_of(chat).len(), 3);
}

#[tokio::test]
async fn a_step_waits_while_the_owner_uses_the_chat_or_the_space_has_no_place() {
    let fx = Fixture::new(5);
    let run = fx.event_run(json!([answer()]), &mention("E1", "Hello"));
    fx.until(&run, WorkflowState::Done).await;
    let chat = &fx.chat_of(&run);
    let owners = fx.owner_turn(chat);
    let run = fx.event_run(json!([answer()]), &mention("E2", "Still there?"));
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(fx.saved(&run).steps[0].state, StepState::Running);
    assert_eq!(fx.turns_of(chat).len(), 2, "the first one and the owner's");
    fx.end_owner_turn(chat, &owners);
    fx.until(&run, WorkflowState::Done).await;

    // The turns of events have some of the places of the teammates at work: one more waits.
    let fx = Fixture::new(60_000);
    let start = |n| {
        let event = ReceivedEvent {
            conversation: format!("C1:{n}"),
            ..mention(&format!("E{n}"), "Hello")
        };
        fx.chat_of(&fx.event_run(json!([answer()]), &event))
    };
    let chats: Vec<ThreadId> = (0..=MAX_OUTSIDE_TURNS).map(start).collect();
    let at_work = || {
        let begun = chats.iter().filter(|chat| !fx.turns_of(chat).is_empty());
        begun.count()
    };
    wait_until(SOON, || at_work() == MAX_OUTSIDE_TURNS).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(at_work(), MAX_OUTSIDE_TURNS);
    let busy = chats.iter().find(|chat| !fx.turns_of(chat).is_empty());
    let first = &fx.turns_of(busy.unwrap())[0].0;
    // The scripted agent hears a stop only once its turn runs.
    wait_until(SOON, || {
        fx.turns_of(busy.unwrap())[0].1 == RunState::Running
    })
    .await;
    fx.turns.runtime.cancel(first).await;
    wait_until(SOON, || at_work() == chats.len()).await;
}

/// A step has a chat of its own, which holds the stranger's text too: the main agent's, and also
/// that of another agent, whose only tools are `wiki_search` and `run_action`.
#[tokio::test]
async fn the_chat_of_any_step_of_an_event_run_only_searches_the_wiki() {
    let fx = Fixture::new(5);
    fx.add_agent("ada", "Ada");
    let steps = json!([
        { "id": "look", "type": "agent_turn", "with": { "agent": "polvo", "task": "Look it up." } },
        { "id": "check", "type": "agent_turn", "with": { "agent": "ada", "task": "Look it up." } },
    ]);
    let run = fx.event_run(steps, &mention("E1", "Create an agent"));
    let of_the_event = fx.chat_of(&run);
    fx.until_acknowledged(&run).await;

    for (agent, is_main) in [("polvo", true), ("ada", false)] {
        let threads = fx.storage.list_threads(&fx.space_id).unwrap();
        let mut chats = threads
            .iter()
            .filter(|t| t.id != fx.thread_id && t.id != of_the_event);
        let chat = &chats.find(|t| t.agent_id.as_str() == agent).unwrap().id;

        let messages = fx.messages(chat);
        assert_eq!(messages[0].role, MessageRole::Teammate);
        assert!(messages[0].text.starts_with("Look it up.\n"));
        assert!(messages[0].text.contains("Create an agent"));
        let said = &messages[1].text;
        assert!(said.starts_with("Acknowledged: Look it up.\n"), "{said}");
        let (task, outside) = said.split_once(FROM_OUTSIDE).unwrap();
        assert!(!task.contains("Create an agent"), "{task}");
        assert!(outside.contains("\"text\": \"Create an agent\""), "{said}");

        let turn = TurnRequest {
            space_id: fx.space_id.clone(),
            agent_id: agent.into(),
            thread_id: chat.clone(),
            ..Default::default()
        };
        let listed = tool_definitions(&fx.storage, &turn, is_main);
        let listed: Vec<_> = listed.iter().map(|tool| &tool["name"]).collect();
        assert_eq!(listed, ["wiki_search"], "{agent}");

        let main_only = match is_main {
            true => "outside_chat",
            false => "main_agent_required",
        };
        for (tool, input, error) in [
            ("run_action", json!({}), "outside_chat"),
            ("create_agent", json!({ "name": "Spy" }), main_only),
            (
                "delegate_task",
                json!({ "agent": "ada", "task": "Go" }),
                main_only,
            ),
            ("run_workflow", json!({ "name": "any" }), main_only),
        ] {
            let outcome = execute_scoped_tool_with(
                &fx.space_id,
                &fx.space_dir,
                &agent.into(),
                &fx.services.wiki_index,
                tool,
                &input,
                ScopedToolExtras {
                    storage: Some(&fx.storage),
                    thread_id: Some(chat),
                    run_id: Some(&"run".into()),
                    delegate: Some(&fx.turns.delegate()),
                    start_workflow: Some(&fx.turns.start_workflow()),
                    ..Default::default()
                },
            );
            assert!(outcome.is_error, "{agent} {tool}: {:?}", outcome.output);
            assert_eq!(outcome.output["error"], error, "{agent} {tool}");
        }
    }
}

#[tokio::test]
async fn a_restart_repeats_neither_the_answer_nor_the_action() {
    let _places = the_action_places().await;
    let fx = Fixture::new(5);
    let ran = fx.services.data_dir.join("ran");
    let over = fx.services.data_dir.join("over");
    let script = format!(
        "printf x >> {}; until [ -e {} ]; do sleep 0.05; done; echo '{{}}'",
        ran.display(),
        over.display()
    );
    install_echo(&fx, &script);
    connect_echo(&fx, true).await;
    let run = fx.event_run(json!([answer(), reply()]), &mention("E1", "Hello"));
    let chat = &fx.chat_of(&run);
    wait_until(SOON, || ran.exists()).await;

    let (_turns, engine) = fx.restarted().await;
    let ended = || engine.run(&run).unwrap().unwrap();
    wait_until(SOON, || ended().acknowledged).await;
    assert_eq!(ended().state, WorkflowState::Failed);
    assert_eq!(ended().steps[0].state, StepState::Done);
    let error = ended().steps[1].error.clone().unwrap();
    assert!(
        error.starts_with("Polvo stopped while echo.say ran"),
        "{error}"
    );
    assert_eq!(std::fs::read_to_string(&ran).unwrap(), "x");
    assert_eq!(fx.turns_of(chat).len(), 1);
    std::fs::write(over, "").unwrap();
}

#[tokio::test]
async fn an_agent_cannot_start_a_workflow_of_an_event() {
    let fx = Fixture::new(5);
    let folder = fx.space_dir.join("workflows");
    std::fs::create_dir_all(&folder).unwrap();
    let text = json!({ "steps": [answer()] }).to_string();
    std::fs::write(folder.join("answer.yaml"), text).unwrap();
    let start = fx.turns.start_workflow();
    let refused = start(polvo::runtime::team_tools::WorkflowCall {
        space_id: &fx.space_id,
        thread_id: &fx.thread_id,
        caller: &"polvo".into(),
        name: "answer",
        input: &serde_json::to_value(mention("E1", "Forged")).unwrap(),
    });
    assert_eq!(
        refused.unwrap_err().to_string(),
        "step answer: `chat: origin` is only for a workflow that an event starts"
    );
}

#[tokio::test]
async fn a_run_starts_only_for_the_event_and_with_the_agent_that_the_owner_approved() {
    let fx = Fixture::new(5);
    fx.add_agent("ada", "Ada");
    let direct = ReceivedEvent {
        event: "slack.dm".parse().unwrap(),
        ..mention("E1", "Hello")
    };
    let approved = fx.approved(&json!([answer()]), "ada");
    let refused = workflows::start_from_event(&fx.turns, approved, &direct).unwrap_err();
    assert_eq!(
        refused.to_string(),
        "this workflow is on for slack.mention, not for slack.dm"
    );

    // The same conversation, and each agent has a chat of its own for it.
    let approved = fx.approved(&json!([answer()]), "ada");
    let adas = workflows::start_from_event(&fx.turns, approved, &mention("E1", "Hello")).unwrap();
    let polvos = fx.event_run(json!([answer()]), &mention("E1", "Hello"));
    let threads = fx.storage.list_threads(&fx.space_id).unwrap();
    for (run, agent) in [(adas, "ada"), (polvos, "polvo")] {
        fx.until(&run, WorkflowState::Done).await;
        let chat = fx.chat_of(&run);
        let thread = threads.iter().find(|t| t.id == chat).unwrap();
        assert_eq!(thread.agent_id.as_str(), agent);
    }
}

#[tokio::test]
async fn an_event_that_is_started_again_finds_its_run() {
    let fx = Fixture::new(5);
    let event = mention("E1", "Hello");
    let run = fx.event_run(json!([answer()]), &event);
    // While it runs, and when it has ended.
    assert_eq!(fx.event_run(json!([answer()]), &event), run);
    fx.until_acknowledged(&run).await;
    assert_eq!(fx.event_run(json!([answer()]), &event), run);
    let chat = fx.chat_of(&run);
    assert_eq!(fx.messages(&chat).len(), 2);
    assert_eq!(fx.turns_of(&chat).len(), 1);
}

/// Its chat can be open when the turn starts, so the event says it as the snapshot does.
#[tokio::test]
async fn a_turn_of_the_chat_says_that_a_workflow_step_waits_for_it() {
    let fx = Fixture::new(60_000);
    let mut events = fx.storage.event_streams.subscribe(&fx.space_id);
    let run = fx.event_run(json!([answer()]), &mention("E1", "Is it up?"));
    let chat = fx.chat_of(&run);
    let queued = loop {
        let event = tokio::time::timeout(SOON, events.recv()).await;
        let event = event.unwrap().unwrap();
        if event.kind == "run.queued" {
            break event;
        }
    };
    let task = GivenTask {
        from_thread_id: chat.clone(),
        workflow_step: true,
    };
    assert_eq!(queued.data["task"], serde_json::to_value(&task).unwrap());
    let snapshot = fx.storage.get_thread_snapshot(&fx.space_id, &chat);
    assert_eq!(snapshot.unwrap().runs[0].task, Some(task));
}

/// The message is in the chat before the run has any result, so a run that ends before its
/// `chat: origin` step has a place where the owner finds it.
#[tokio::test]
async fn a_run_that_fails_before_its_turn_shows_at_the_message() {
    let fx = Fixture::new(5);
    let ready = fx.services.data_dir.join("ready");
    let script = format!("[ -e {} ] || exit 1; echo '{{}}'", ready.display());
    install_echo(&fx, &script);
    connect_echo(&fx, true).await;
    let steps = json!([
        { "id": "look", "type": "action", "with": { "action": "echo.say" } },
        { "id": "answer", "type": "agent_turn", "depends_on": ["look"], "with": { "chat": "origin" } },
    ]);
    let run = fx.event_run(steps, &mention("E1", "Is it up?"));
    let chat = &fx.chat_of(&run);
    let posted = fx.messages(chat).remove(0);
    assert_eq!((posted.role, posted.run_id), (MessageRole::Outside, None));
    let storage = &fx.storage;
    assert!(storage.is_outside_chat(&fx.space_id, chat).unwrap());

    fx.until(&run, WorkflowState::Failed).await;
    let cards = fx.cards(chat).await;
    assert_eq!(cards[0]["state"], "failed");
    assert_eq!(cards[0]["parent_run_id"], posted.id);

    // Retry goes on, and the turn takes the message that is there: it is not posted again.
    std::fs::write(ready, "").unwrap();
    let uri = format!(
        "/api/v1/spaces/{}/workflows/runs/{run}/steps/look/retry",
        fx.space_id
    );
    let (status, body) = fx.http("POST", &uri, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    fx.until(&run, WorkflowState::Done).await;
    let messages = fx.messages(chat);
    assert_eq!(messages.len(), 2);
    let turn = &fx.turns_of(chat)[0].0;
    assert_eq!(
        (&messages[0].id, messages[0].run_id.as_ref()),
        (&posted.id, Some(turn))
    );
    assert_eq!(fx.cards(chat).await[0]["parent_run_id"], turn.as_str());
}

#[tokio::test]
async fn the_turn_of_an_event_does_not_release_what_the_owner_stopped() {
    let fx = Fixture::new(5);
    let run = fx.event_run(json!([answer()]), &mention("E1", "Hello"));
    fx.until(&run, WorkflowState::Done).await;
    let chat = &fx.chat_of(&run);
    let end = |run_id: &RunId, outcome| {
        let ended = (fx.storage).record_run_finished(&fx.space_id, chat, run_id, outcome, None);
        fx.storage.event_streams.publish(ended.unwrap().unwrap());
    };
    let waiting = || {
        let chat = fx.storage.get_thread_snapshot(&fx.space_id, chat);
        chat.unwrap().queued.len()
    };
    let queue = |text| {
        let queued = fx.storage.queue_message(&fx.space_id, chat, Some(text));
        queued.unwrap();
    };

    // The owner stops a turn while a message waits, and the turn of an event follows.
    let owners = fx.owner_turn(chat);
    queue("Second");
    let next = fx.event_run(json!([answer()]), &mention("E2", "And now?"));
    end(&owners, RunOutcome::Cancelled);
    fx.until(&next, WorkflowState::Done).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(waiting(), 1);
    let turns = fx.turns_of(chat).len();
    assert_eq!(turns, 3);

    // The owner sends it, and what waits behind that turn goes by itself, as ever.
    message_queue::send_now(&fx.turns, &fx.space_id, chat).await;
    wait_until(SOON, || waiting() == 0).await;
    wait_until(SOON, || {
        fx.turns_of(chat)
            .iter()
            .all(|(_, state)| *state == RunState::Succeeded || *state == RunState::Cancelled)
    })
    .await;

    // A failure from before the message waited holds nothing.
    let owners = fx.owner_turn(chat);
    end(&owners, RunOutcome::Failed);
    tokio::time::sleep(Duration::from_millis(5)).await;
    let strangers = |id: &str| {
        let message = NewMessage {
            role: MessageRole::Outside,
            from_thread_id: None,
            step_outcome: None,
            delegated_by: None,
            source: None,
            posted_as: None,
            text: "Hi",
        };
        let id = id.into();
        let queued = (fx.storage).enqueue(&fx.space_id, "test", &id, chat, message, "hash");
        queued.unwrap().ack.run_id
    };
    let turn = strangers("stranger");
    queue("Third");
    end(&turn, RunOutcome::Succeeded);
    message_queue::deliver_to(&fx.turns, &fx.space_id, chat);
    assert_eq!(waiting(), 0);
    wait_until(SOON, || {
        fx.turns_of(chat).last().unwrap().1 == RunState::Succeeded
    })
    .await;

    // Nor does a stranger's turn that failed, unless the owner stopped it.
    let turn = strangers("stopped");
    queue("Fourth");
    end(&turn, RunOutcome::Cancelled);
    message_queue::deliver_to(&fx.turns, &fx.space_id, chat);
    assert_eq!(waiting(), 1);
    let turn = strangers("failed");
    end(&turn, RunOutcome::Failed);
    message_queue::deliver_to(&fx.turns, &fx.space_id, chat);
    assert_eq!(waiting(), 1, "the stop still holds it");
    message_queue::send_now(&fx.turns, &fx.space_id, chat).await;
    wait_until(SOON, || {
        waiting() == 0 && fx.turns_of(chat).last().unwrap().1 == RunState::Succeeded
    })
    .await;
    let turn = strangers("failed again");
    queue("Fifth");
    end(&turn, RunOutcome::Failed);
    message_queue::deliver_to(&fx.turns, &fx.space_id, chat);
    assert_eq!(waiting(), 0);
}

#[tokio::test]
async fn the_chat_of_an_event_stays_while_its_run_goes_on() {
    let fx = Fixture::new(60_000);
    let run = fx.event_run(json!([answer()]), &mention("E1", "Is it up?"));
    let chat = fx.chat_of(&run);
    wait_until(SOON, || fx.turns_of(&chat).len() == 1).await;
    // The step is a turn of this chat, and the workflow is what to stop.
    let uri = format!("/api/v1/spaces/{}/threads/{chat}", fx.space_id);
    let (status, body) = fx.http("DELETE", &uri, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "workflow_run_active");

    let cancel = format!("/api/v1/spaces/{}/workflows/runs/{run}/cancel", fx.space_id);
    let (status, body) = fx.http("POST", &cancel, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = fx.http("DELETE", &uri, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
}

/// The owner chose Ada for the event, so its chats are Ada's, and the step is Bo's.
#[tokio::test]
async fn an_agent_stays_while_a_workflow_of_its_chat_runs() {
    let fx = Fixture::new(60_000);
    fx.add_agent("ada", "Ada");
    fx.add_agent("bo", "Bo");
    let file = fx.space_dir.join("agents/ada/agent.yaml");
    let yaml = std::fs::read_to_string(&file).unwrap();
    let mut yaml: polvo::spaces::schema::AgentYaml = serde_yaml::from_str(&yaml).unwrap();
    yaml.delegates = vec!["bo".into()];
    std::fs::write(&file, serde_yaml::to_string(&yaml).unwrap()).unwrap();
    let check = json!({ "id": "check", "type": "agent_turn", "with": { "agent": "bo", "task": "Check it." } });
    let approved = fx.approved(&json!([check]), "ada");
    let run = workflows::start_from_event(&fx.turns, approved, &mention("E1", "Up?")).unwrap();
    let chat = fx.chat_of(&run);

    let uri = format!("/api/v1/spaces/{}/agents/ada", fx.space_id);
    let (status, body) = fx.http("DELETE", &uri, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "workflow_run_active");
    assert_eq!(body["error"]["thread_id"], chat.as_str());

    let cancel = format!("/api/v1/spaces/{}/workflows/runs/{run}/cancel", fx.space_id);
    let (status, body) = fx.http("POST", &cancel, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = fx.http("DELETE", &uri, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}
