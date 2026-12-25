mod support;

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use http::StatusCode;
use polvo::message_queue;
use polvo::runtime::handoff::maybe_handoff_prompt;
use polvo::runtime::steers::{Steer, Steers};
use polvo::runtime::{Runtime, RuntimeEvent, ScriptedRuntime, Steered, TurnRequest};
use polvo::storage::{NewMessage, Sent, Storage};
use polvo::turns::Turns;
use polvo::types::{MessageRole, OutsideSource, RunId, RunOutcome, ThreadId};
use polvo::workflows::TURN_HOOKS;
use serde_json::{Value, json};
use support::{Fixture, wait_until};
use tokio::sync::mpsc::{Sender, UnboundedReceiver, UnboundedSender, unbounded_channel};

const SOON: Duration = Duration::from_secs(5);

impl Fixture {
    fn chat(&self) -> String {
        format!(
            "/api/v1/spaces/{}/threads/{}",
            self.space_id, self.thread_id
        )
    }

    /// Sends a message as the owner's page does, and gives the ack.
    async fn say(&self, request_id: &str, text: &str) -> Value {
        let body = json!({
            "v": 1, "command": "send", "space_id": self.space_id, "thread_id": self.thread_id,
            "request_id": request_id, "text": text,
        });
        let uri = format!("/api/v1/spaces/{}/commands", self.space_id);
        let (status, ack) = self.http("POST", &uri, Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{ack}");
        ack
    }

    /// The texts that wait in the chat, as a page reads them.
    async fn queued(&self) -> Vec<String> {
        let (_, snapshot) = self.http("GET", &self.chat(), None).await;
        let queued = snapshot["queued"].as_array().unwrap();
        queued
            .iter()
            .map(|message| message["text"].as_str().unwrap().to_string())
            .collect()
    }

    /// What the owner said in the chat, and how many turns it had.
    fn said(&self) -> (Vec<String>, usize) {
        let chat = self
            .storage
            .get_thread_snapshot(&self.space_id, &self.thread_id);
        let chat = chat.unwrap();
        let said = chat.messages.into_iter();
        let said = said.filter(|m| m.role == MessageRole::User).map(|m| m.text);
        (said.collect(), chat.runs.len())
    }

    fn last_outcome(&self) -> Option<RunOutcome> {
        let chat = self
            .storage
            .get_thread_snapshot(&self.space_id, &self.thread_id);
        chat.unwrap().runs.last().and_then(|run| run.outcome)
    }

    async fn free(&self) {
        wait_until(SOON, || self.last_outcome().is_some()).await;
    }
}

#[tokio::test]
async fn what_is_sent_to_a_busy_chat_waits_and_goes_as_one_message_when_the_turn_ends() {
    let fx = Fixture::new(300);
    let mut stream = fx.open_stream(&fx.space_id).await;
    let first = fx.say("q1", "First").await;
    assert!(first["run_id"].is_string());

    let second = fx.say("q2", "Second").await;
    assert_eq!(second["queued"]["text"], "Second");
    assert!(second.get("run_id").is_none(), "{second}");
    // The same request again queues nothing more.
    assert_eq!(fx.say("q2", "Second").await, second);
    fx.say("q3", "Third\n\n[a.txt](/workspace/attachments/a.txt)")
        .await;
    assert_eq!(fx.queued().await.len(), 2);
    assert_eq!(fx.said().0, ["First"]);

    // No page asks for it: the end of the turn sends both as one message, which starts one turn.
    wait_until(SOON, || fx.said().0.len() == 2).await;
    let (said, turns) = fx.said();
    assert_eq!(
        said[1],
        "Second\n\nThird\n\n[a.txt](/workspace/attachments/a.txt)"
    );
    assert_eq!(turns, 2);
    assert!(fx.queued().await.is_empty());

    // Open pages were told each time what waits.
    let mut waiting = Vec::new();
    while waiting.len() < 3 {
        let event = stream.next(SOON).await.unwrap().unwrap();
        if event.kind == "queue.changed" {
            assert_eq!(event.thread_id, fx.thread_id);
            waiting.push(event.data["queued"].as_array().unwrap().len());
        }
    }
    assert_eq!(waiting, [1, 2, 0]);
}

#[tokio::test]
async fn after_a_stop_the_queue_waits_until_the_owner_sends_it() {
    let fx = Fixture::new(300);
    let first = fx.say("q1", "First").await;
    fx.say("q2", "Second").await;
    let stop = json!({
        "v": 1, "command": "cancel", "space_id": fx.space_id, "run_id": first["run_id"],
        "request_id": "c1",
    });
    let uri = format!("/api/v1/spaces/{}/commands", fx.space_id);
    fx.http("POST", &uri, Some(stop)).await;
    fx.free().await;
    assert_eq!(fx.last_outcome(), Some(RunOutcome::Cancelled));
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(fx.queued().await, ["Second"]);
    assert_eq!(fx.said().0, ["First"]);

    let (status, _) = fx
        .http("POST", &format!("{}/queue/send", fx.chat()), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(fx.said().0, ["First", "Second"]);
    assert!(fx.queued().await.is_empty());
}

/// Every turn runs an action and then fails.
struct ActsAndFails;

#[async_trait::async_trait]
impl Runtime for ActsAndFails {
    async fn run_turn(&self, req: TurnRequest, sink: Sender<RuntimeEvent>) {
        tokio::time::sleep(Duration::from_millis(300)).await;
        req.ran_an_action.store(true, Ordering::Relaxed);
        let (outcome, error) = (RunOutcome::Failed, None);
        let _ = sink
            .send(RuntimeEvent::RunFinished { outcome, error })
            .await;
    }

    async fn cancel(&self, _: &RunId) {}
}

/// An action is never repeated by itself. What waits behind the failed turn starts no turn, and
/// when the owner sends it, the agent gets the owner's new words and not the old ones again.
#[tokio::test]
async fn the_queue_does_not_run_a_turn_again_in_which_an_action_ran() {
    let fx = Fixture::with_runtime(Arc::new(ActsAndFails));
    fx.say("q1", "First").await;
    fx.say("q2", "Second").await;
    fx.free().await;
    message_queue::deliver(&fx.turns, &fx.space_id);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(fx.said(), (vec!["First".to_string()], 1));
    assert_eq!(fx.queued().await, ["Second"]);

    let send = format!("{}/queue/send", fx.chat());
    fx.http("POST", &send, None).await;
    fx.free().await;
    let said = vec!["First".to_string(), "Second".to_string()];
    assert_eq!(fx.said(), (said, 2));
    assert!(fx.queued().await.is_empty());
}

#[tokio::test]
async fn send_now_stops_the_agent_and_sends_all_that_waits_with_what_was_just_written() {
    let fx = Fixture::new(2_000);
    fx.say("q1", "First").await;
    fx.say("q2", "Second").await;
    let body = json!({ "text": "Third" });
    let (status, _) = fx
        .http("POST", &format!("{}/queue/send", fx.chat()), Some(body))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    wait_until(SOON, || fx.said().0.len() == 2).await;
    assert_eq!(fx.said().0[1], "Second\n\nThird");
    let chat = fx.storage.get_thread_snapshot(&fx.space_id, &fx.thread_id);
    assert_eq!(chat.unwrap().runs[0].outcome, Some(RunOutcome::Cancelled));
    assert!(fx.queued().await.is_empty());

    // The next stop is a stop like any other: what waits then is not sent.
    let second = fx.said().1;
    fx.say("q4", "Fourth").await;
    let chat = fx.storage.get_thread_snapshot(&fx.space_id, &fx.thread_id);
    fx.turns.runtime.cancel(&chat.unwrap().runs[1].id).await;
    wait_until(SOON, || fx.last_outcome() == Some(RunOutcome::Cancelled)).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(fx.queued().await, ["Fourth"]);
    assert_eq!(fx.said().1, second);
}

#[tokio::test]
async fn send_now_with_nothing_waiting_leaves_the_agent_at_work() {
    let fx = Fixture::new(200);
    fx.say("q1", "First").await;
    let (status, _) = fx
        .http("POST", &format!("{}/queue/send", fx.chat()), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    // A blank text is no message: nothing waits, so the agent is not stopped for it.
    let (status, _) = fx
        .http(
            "POST",
            &format!("{}/queue/send", fx.chat()),
            Some(json!({ "text": " \n" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(fx.queued().await.is_empty());
    fx.free().await;
    assert_eq!(fx.last_outcome(), Some(RunOutcome::Succeeded));
    assert_eq!(fx.said(), (vec!["First".to_string()], 1));
}

#[tokio::test]
async fn send_now_in_a_chat_that_is_not_there_says_so() {
    let fx = Fixture::new(20);
    let uri = format!("/api/v1/spaces/{}/threads/nowhere/queue/send", fx.space_id);
    for body in [None, Some(json!({ "text": "Hello" }))] {
        let (status, error) = fx.http("POST", &uri, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(error["error"]["code"], "thread_not_found", "{error}");
    }
}

#[tokio::test]
async fn open_pages_are_told_of_each_change_in_the_order_of_the_changes() {
    let fx = Fixture::new(20);
    let mut told = fx.storage.hub.subscribe(&fx.space_id);
    let run_id = a_turn_and_a_waiting_message(&fx);
    fx.storage
        .record_run_finished(
            &fx.space_id,
            &fx.thread_id,
            &run_id,
            RunOutcome::Succeeded,
            None,
        )
        .unwrap();
    // The queue is sent, and before its turn has run a line the owner sends one more message.
    let sent = fx.storage.send_queue(&fx.space_id, &fx.thread_id, false);
    assert!(sent.unwrap().unwrap().1.events.is_empty());
    let next = fx.storage.send_or_queue(
        &fx.space_id,
        "owner",
        &"q2".into(),
        &fx.thread_id,
        "Next",
        "h2",
    );
    assert!(matches!(next.unwrap(), Sent::Queued(_)));

    let mut cursors = Vec::new();
    let mut waiting = Vec::new();
    while let Ok(event) = told.try_recv() {
        cursors.push(event.cursor);
        if event.kind == "queue.changed" {
            waiting.push(event.data["queued"].as_array().unwrap().len());
        }
    }
    // The empty queue is told before the message that came after it, not when the turn starts.
    assert_eq!(waiting, [1, 0, 1]);
    assert!(cursors.is_sorted(), "{cursors:?}");
}

#[tokio::test]
async fn a_removed_message_comes_back_with_its_text_and_is_not_sent() {
    let fx = Fixture::new(300);
    fx.say("q1", "First").await;
    let second = fx.say("q2", "Second").await;
    fx.say("q3", "Third").await;
    let uri = format!(
        "{}/queue/{}",
        fx.chat(),
        second["queued"]["id"].as_str().unwrap()
    );
    let (status, removed) = fx.http("DELETE", &uri, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(removed["text"], "Second");
    assert_eq!(fx.queued().await, ["Third"]);

    let (status, gone) = fx.http("DELETE", &uri, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(gone["error"]["code"], "queued_message_not_found");

    wait_until(SOON, || fx.said().0.len() == 2).await;
    assert_eq!(fx.said().0, ["First", "Third"]);
}

/// The same database after a stop of the server, as `main` opens it.
fn restarted(fx: &Fixture) -> Turns {
    let storage = Storage::open(&fx.services.data_dir.join("polvo.sqlite3")).unwrap();
    storage.mark_interrupted_on_startup().unwrap();
    let runtime = Arc::new(ScriptedRuntime::new(20));
    Turns::new(storage, runtime, TURN_HOOKS, fx.services.data_dir.clone())
}

/// A turn of the owner that has not ended, and a message that waits behind it.
fn a_turn_and_a_waiting_message(fx: &Fixture) -> polvo::types::RunId {
    let storage = &fx.storage;
    let turn = storage
        .enqueue_send(
            &fx.space_id,
            "owner",
            &"q1".into(),
            &fx.thread_id,
            "First",
            "h",
        )
        .unwrap();
    storage
        .queue_message(&fx.space_id, &fx.thread_id, Some("Second"))
        .unwrap();
    turn.ack.run_id
}

#[tokio::test]
async fn a_start_of_the_server_sends_what_waited_behind_a_turn_that_had_ended() {
    let fx = Fixture::new(20);
    let run_id = a_turn_and_a_waiting_message(&fx);
    // The server stopped between the end of the turn and the delivery.
    fx.storage
        .record_run_finished(
            &fx.space_id,
            &fx.thread_id,
            &run_id,
            RunOutcome::Succeeded,
            None,
        )
        .unwrap();

    let turns = restarted(&fx);
    message_queue::deliver(&turns, &fx.space_id);
    assert_eq!(fx.said().0, ["First", "Second"]);
    // A second start has nothing more to send.
    message_queue::deliver(&turns, &fx.space_id);
    assert_eq!(fx.said().0.len(), 2);
}

#[tokio::test]
async fn a_start_of_the_server_keeps_what_waited_behind_a_turn_that_it_cut_off() {
    let fx = Fixture::new(20);
    a_turn_and_a_waiting_message(&fx);
    let turns = restarted(&fx);
    message_queue::deliver(&turns, &fx.space_id);
    assert_eq!(fx.said().0, ["First"]);
    assert_eq!(fx.queued().await, ["Second"]);
}

#[tokio::test]
async fn what_waits_goes_with_its_chat() {
    let fx = Fixture::new(20);
    let other: ThreadId = fx
        .storage
        .create_thread(&fx.space_id, &"polvo".into(), "Other")
        .unwrap()
        .id;
    fx.storage
        .queue_message(&fx.space_id, &other, Some("Later"))
        .unwrap();
    assert_eq!(
        fx.storage.threads_with_queue(&fx.space_id).unwrap(),
        std::slice::from_ref(&other)
    );
    fx.storage.delete_thread(&fx.space_id, &other).unwrap();
    assert!(
        fx.storage
            .threads_with_queue(&fx.space_id)
            .unwrap()
            .is_empty()
    );
}

/// What the test tells the agent to do next.
#[derive(Debug)]
enum Step {
    /// Uses a tool.
    Work,
    /// Takes the message that it was offered.
    Take,
    Refuse,
    End(RunOutcome),
}

/// An agent that does what the test says, and can be offered a message while it works.
struct Steerable {
    steps: tokio::sync::Mutex<UnboundedReceiver<Step>>,
    steers: Steers,
    stop: tokio::sync::Notify,
    /// Everything that the agent got, in order.
    got: Mutex<Vec<String>>,
    offered: Mutex<Vec<String>>,
}

impl Steerable {
    fn start() -> (Fixture, Arc<Self>, UnboundedSender<Step>) {
        let (tell, steps) = unbounded_channel();
        let agent = Arc::new(Self {
            steps: steps.into(),
            steers: Steers::default(),
            stop: Default::default(),
            got: Default::default(),
            offered: Default::default(),
        });
        (Fixture::with_runtime(agent.clone()), agent, tell)
    }

    fn got(&self) -> Vec<String> {
        self.got.lock().unwrap().clone()
    }

    fn offered(&self) -> Vec<String> {
        self.offered.lock().unwrap().clone()
    }

    async fn is_offered(&self, texts: &[&str]) {
        wait_until(SOON, || self.offered() == texts).await;
    }
}

#[async_trait::async_trait]
impl Runtime for Steerable {
    async fn run_turn(&self, req: TurnRequest, sink: Sender<RuntimeEvent>) {
        self.got.lock().unwrap().push(req.text);
        let mut steers = self.steers.open(&req.run_id);
        let mut steps = self.steps.lock().await;
        let mut held: Option<Steer> = None;
        let _ = sink.send(RuntimeEvent::RunStarted).await;
        let mut calls = 0;
        let outcome = loop {
            let step = tokio::select! {
                () = self.stop.notified() => break RunOutcome::Cancelled,
                Some(steer) = steers.next() => {
                    self.offered.lock().unwrap().push(steer.text.clone());
                    held = Some(steer);
                    continue;
                }
                step = steps.recv() => step.unwrap(),
            };
            match step {
                Step::Work => {
                    calls += 1;
                    let id = format!("{}-{calls}", req.run_id);
                    let started = RuntimeEvent::ToolStarted {
                        tool_call_id: id.clone(),
                        name: "bash".to_string(),
                        input: json!({}),
                    };
                    let finished = RuntimeEvent::ToolFinished {
                        tool_call_id: id,
                        is_error: false,
                        output: String::new(),
                        images: Vec::new(),
                    };
                    let _ = sink.send(started).await;
                    let _ = sink.send(finished).await;
                }
                Step::Take => {
                    let steer = held.take().unwrap();
                    self.got.lock().unwrap().push(steer.text);
                    let _ = steer.reply.send(Steered::Taken);
                }
                Step::Refuse => {
                    let _ = held.take().unwrap().reply.send(Steered::NotTaken);
                }
                Step::End(outcome) => break outcome,
            }
        };
        drop((held, steers));
        let ended = RuntimeEvent::RunFinished {
            outcome,
            error: None,
        };
        let _ = sink.send(ended).await;
    }

    async fn cancel(&self, _: &RunId) {
        self.stop.notify_one();
    }

    async fn steer(&self, run_id: &RunId, text: &str) -> Steered {
        self.steers.steer(run_id, text).await
    }
}

#[tokio::test]
async fn what_waits_goes_into_the_running_turn_as_one_message_when_its_tools_have_ended() {
    let (fx, agent, tell) = Steerable::start();
    let first = fx.say("q1", "First").await;
    fx.say("q2", "Second").await;
    fx.say("q3", "Third").await;
    assert!(agent.offered().is_empty());
    tell.send(Step::Work).unwrap();
    agent.is_offered(&["Second\n\nThird"]).await;
    let mut told = fx.storage.hub.subscribe(&fx.space_id);
    // The agent has not answered: both still wait, on every page.
    assert_eq!(fx.queued().await, ["Second", "Third"]);
    fx.say("q4", "Fourth").await;

    tell.send(Step::Take).unwrap();
    wait_until(SOON, || fx.said().0.len() == 2).await;
    assert_eq!(
        fx.said(),
        (vec!["First".into(), "Second\n\nThird".into()], 1)
    );
    assert_eq!(fx.queued().await, ["Fourth"]);
    let chat = fx.storage.get_thread_snapshot(&fx.space_id, &fx.thread_id);
    let chat = chat.unwrap();
    let taken = chat.messages.last().unwrap();
    assert_eq!(taken.run_id.as_ref().unwrap().as_str(), first["run_id"]);
    assert!(taken.created_at >= *chat.tools[0].finished_at.as_ref().unwrap());

    // Open pages get the message first, then the queue without it.
    let mut changes = Vec::new();
    while let Ok(event) = told.try_recv() {
        if event.kind == "message.created" {
            changes.push(event.data["text"].as_str().unwrap().to_string());
        } else if event.kind == "queue.changed" {
            changes.push(event.data["queued"].as_array().unwrap().len().to_string());
        }
    }
    assert_eq!(changes, ["3", "Second\n\nThird", "1"]);

    // What came after the offer goes with the end of the turn, and nothing goes twice.
    tell.send(Step::End(RunOutcome::Succeeded)).unwrap();
    wait_until(SOON, || agent.got().len() == 3).await;
    tell.send(Step::End(RunOutcome::Succeeded)).unwrap();
    fx.free().await;
    message_queue::deliver(&fx.turns, &fx.space_id);
    assert_eq!(agent.got(), ["First", "Second\n\nThird", "Fourth"]);
    assert_eq!(fx.said().1, 2);
}

#[tokio::test]
async fn what_the_turn_does_not_take_is_offered_again_and_goes_at_its_end() {
    let (fx, agent, tell) = Steerable::start();
    fx.say("q1", "First").await;
    fx.say("q2", "Second").await;
    tell.send(Step::Work).unwrap();
    agent.is_offered(&["Second"]).await;
    tell.send(Step::Refuse).unwrap();
    // After the next tools. A message that joined meanwhile goes with it.
    fx.say("q3", "Third").await;
    let start = std::time::Instant::now();
    while agent.offered().len() < 2 {
        assert!(start.elapsed() < SOON, "it is offered again");
        tell.send(Step::Work).unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(agent.offered()[1], "Second\n\nThird");
    tell.send(Step::End(RunOutcome::Succeeded)).unwrap();
    wait_until(SOON, || agent.got().len() == 2).await;
    assert_eq!(agent.got(), ["First", "Second\n\nThird"]);
    assert_eq!(fx.said().1, 2);
    assert!(fx.queued().await.is_empty());
}

#[tokio::test]
async fn a_message_taken_just_as_the_turn_ends_is_not_sent_again() {
    for outcome in [RunOutcome::Succeeded, RunOutcome::Failed] {
        let (fx, agent, tell) = Steerable::start();
        fx.say("q1", "First").await;
        fx.say("q2", "Second").await;
        tell.send(Step::Work).unwrap();
        agent.is_offered(&["Second"]).await;
        tell.send(Step::Take).unwrap();
        tell.send(Step::End(outcome)).unwrap();
        fx.free().await;
        message_queue::deliver(&fx.turns, &fx.space_id);
        assert!(fx.queued().await.is_empty());
        assert_eq!(fx.said(), (vec!["First".into(), "Second".into()], 1));
        assert_eq!(agent.got(), ["First", "Second"]);
    }
}

#[tokio::test]
async fn a_stop_or_a_failure_before_the_answer_leaves_the_message_waiting_for_the_owner() {
    for stop in [true, false] {
        let (fx, agent, tell) = Steerable::start();
        let first = fx.say("q1", "First").await;
        fx.say("q2", "Second").await;
        tell.send(Step::Work).unwrap();
        agent.is_offered(&["Second"]).await;
        if stop {
            let run_id = first["run_id"].as_str().unwrap().into();
            fx.turns.runtime.cancel(&run_id).await;
        } else {
            tell.send(Step::End(RunOutcome::Failed)).unwrap();
        }
        fx.free().await;
        message_queue::deliver(&fx.turns, &fx.space_id);
        assert_eq!(fx.queued().await, ["Second"]);
        assert_eq!(agent.got(), ["First"]);

        let send = format!("{}/queue/send", fx.chat());
        fx.http("POST", &send, None).await;
        wait_until(SOON, || agent.got().len() == 2).await;
        assert_eq!(agent.got(), ["First", "Second"]);
        assert!(fx.queued().await.is_empty());
    }
}

#[tokio::test]
async fn send_now_while_the_message_is_offered_sends_it_once() {
    let (fx, agent, tell) = Steerable::start();
    fx.say("q1", "First").await;
    fx.say("q2", "Second").await;
    tell.send(Step::Work).unwrap();
    agent.is_offered(&["Second"]).await;
    let send = format!("{}/queue/send", fx.chat());
    fx.http("POST", &send, Some(json!({ "text": "Third" })))
        .await;
    wait_until(SOON, || agent.got().len() == 2).await;
    assert_eq!(agent.got(), ["First", "Second\n\nThird"]);
    assert!(fx.queued().await.is_empty());
}

#[tokio::test]
async fn a_message_that_was_offered_cannot_be_taken_out_unless_the_turn_refuses_it() {
    let (fx, agent, tell) = Steerable::start();
    fx.say("q1", "First").await;
    let second = fx.say("q2", "Second").await;
    let of = |message: &Value| {
        let id = message["queued"]["id"].as_str().unwrap();
        format!("{}/queue/{id}", fx.chat())
    };
    tell.send(Step::Work).unwrap();
    agent.is_offered(&["Second"]).await;
    // As for a message that was just sent. One that came after the offer is free.
    let (status, error) = fx.http("DELETE", &of(&second), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(error["error"]["code"], "queued_message_not_found");
    let third = fx.say("q3", "Third").await;
    let (status, _) = fx.http("DELETE", &of(&third), None).await;
    assert_eq!(status, StatusCode::OK);

    tell.send(Step::Refuse).unwrap();
    let start = std::time::Instant::now();
    while fx.http("DELETE", &of(&second), None).await.0 != StatusCode::OK {
        assert!(start.elapsed() < SOON, "it can be taken out again");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tell.send(Step::Work).unwrap();
    tell.send(Step::End(RunOutcome::Succeeded)).unwrap();
    fx.free().await;
    assert_eq!(agent.got(), ["First"]);
    assert_eq!(fx.said(), (vec!["First".into()], 1));

    let fourth = {
        fx.say("q4", "Again").await;
        fx.say("q5", "Fourth").await
    };
    tell.send(Step::Work).unwrap();
    agent.is_offered(&["Second", "Fourth"]).await;
    tell.send(Step::Take).unwrap();
    wait_until(SOON, || fx.said().0.len() == 3).await;
    let (status, _) = fx.http("DELETE", &of(&fourth), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_restart_neither_loses_an_offered_message_nor_repeats_a_taken_one() {
    for take in [true, false] {
        let (fx, agent, tell) = Steerable::start();
        fx.say("q1", "First").await;
        fx.say("q2", "Second").await;
        tell.send(Step::Work).unwrap();
        agent.is_offered(&["Second"]).await;
        if take {
            tell.send(Step::Take).unwrap();
            wait_until(SOON, || fx.said().0.len() == 2).await;
        }
        // The server stops here, and the turn with it.
        let turns = restarted(&fx);
        message_queue::deliver(&turns, &fx.space_id);
        let waits: &[&str] = if take { &[] } else { &["Second"] };
        assert_eq!(fx.queued().await, waits);
        assert_eq!(fx.said().1, 1);

        // The next turn does not bring the message that the agent took as one it missed.
        fx.say("q3", "Next").await;
        let (space, thread) = (&fx.space_id, &fx.thread_id);
        let prompt =
            maybe_handoff_prompt(Some(&fx.storage), space, thread, Some("session"), "Next");
        assert_eq!(prompt, "Next");
    }
}

/// Its reply can go to people outside, and the owner did not write to them.
#[tokio::test]
async fn the_owners_message_is_not_put_into_a_turn_about_something_from_outside() {
    let (fx, agent, tell) = Steerable::start();
    let source = OutsideSource {
        service: "slack".parse().unwrap(),
        sender: "U1".to_string(),
    };
    let message = NewMessage {
        role: MessageRole::Outside,
        from_thread_id: None,
        step_outcome: None,
        delegated_by: None,
        source: Some(&source),
        posted_as: None,
        text: "Hello?",
    };
    let (space, thread) = (&fx.space_id, &fx.thread_id);
    let queued = (fx.storage).enqueue(space, "extension", &"e1".into(), thread, message, "h");
    fx.turns
        .start(space, thread, "Hello?".to_string(), queued.unwrap());
    fx.say("q1", "For you only").await;
    tell.send(Step::Work).unwrap();
    tell.send(Step::End(RunOutcome::Succeeded)).unwrap();
    wait_until(SOON, || agent.got().len() == 2).await;
    assert!(agent.offered().is_empty());
    assert_eq!(agent.got()[1], "For you only");
}
