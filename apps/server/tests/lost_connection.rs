//! Sandcrab loses the connection to a command, or the whole sandbox. Its real engine runs the
//! turn, with a scripted model and a stand-in for the sandbox.

mod support;

use std::sync::Arc;
use std::time::Duration;

use http::StatusCode;
use polvo::runtime::crab::session::{TurnExecutionContext, drain_turn_events};
use polvo::runtime::steers::Steers;
use polvo::runtime::tools::{ScopedToolExtras, execute_scoped_tool_with};
use polvo::runtime::turn_output::TurnOutput;
use polvo::runtime::{Runtime, RuntimeEvent, TurnRequest};
use polvo::types::{MessageRole, RunId, RunOutcome};
use sandcrab_agent::engine::exec::fake::FakeExecutor;
use sandcrab_agent::engine::{self, EngineConfig};
use sandcrab_agent::llm::fake::{ScriptedLlm, reply, text, tool_use};
use sandcrab_sdk::ToolError;
use serde_json::{Value, json};
use support::{Fixture, wait_until};
use tokio::sync::Semaphore;
use tokio::sync::mpsc::Sender;

const SOON: Duration = Duration::from_secs(20);
const ANSWER: &str = "The work is done.";

/// Every turn loses its first command, runs two more and answers.
struct LosesOneCommand {
    /// What Sandcrab says of the loss: the sandbox is gone, not only the connection to the command.
    sandbox_gone: bool,
    /// Turns wait until this is open, so that a message can wait behind one.
    gate: Arc<Semaphore>,
}

#[async_trait::async_trait]
impl Runtime for LosesOneCommand {
    async fn run_turn(&self, turn: TurnRequest, sink: Sender<RuntimeEvent>) {
        let _ = sink.send(RuntimeEvent::RunStarted).await;
        let _open = self.gate.acquire().await.unwrap();
        let bash = |id: &str, command: &str| {
            let call = tool_use(id, "bash", json!({ "command": command }));
            reply(vec![call], "tool_use")
        };
        let model = ScriptedLlm::new(vec![
            bash("c1", "lost"),
            bash("c2", "echo again"),
            bash("c3", "echo more"),
            reply(vec![text(ANSWER)], "end_turn"),
        ]);
        let fatal = self.sandbox_gone;
        // As `engine/bash.rs` of Sandcrab: an error that is not fatal is a result for the model.
        let sandbox = FakeExecutor::new().on("bash", move |input| {
            if input["command"] != "lost" {
                return Ok(json!({ "exit_code": 0, "stdout": "ok" }));
            }
            let error = ToolError {
                code: "transport_error".into(),
                message: "the connection to the command was lost before it ended".into(),
                fatal,
            };
            if fatal {
                Err(error)
            } else {
                Ok(error.to_json())
            }
        });
        let config = EngineConfig::new(Arc::new(model), Arc::new(sandbox), "", Vec::new());
        let (handle, mut events) = engine::start(config);
        handle.prompt(&turn.text).unwrap();
        let ctx = TurnExecutionContext {
            turn: turn.clone(),
            cancel: tokio::sync::watch::channel(false).1,
            provider: "fake".into(),
            account_alias: "fake".into(),
            served_model: "fake".into(),
            space_root: None,
            services: None,
        };
        let output = TurnOutput::new(&turn, "fake", "fake", &sink);
        let steers = Steers::default().open(&turn.run_id);
        let end = drain_turn_events(&ctx, &handle, &mut events, steers, output).await;
        let (outcome, error) = (end.outcome, end.error);
        let _ = sink
            .send(RuntimeEvent::RunFinished { outcome, error })
            .await;
    }

    async fn cancel(&self, _: &RunId) {}
}

impl Fixture {
    async fn get(&self, path: &str) -> Value {
        let uri = format!("/api/v1/spaces/{}/{path}", self.space_id);
        let (status, body) = self.http("GET", &uri, None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    }

    async fn say(&self, request_id: &str, text: &str) {
        let body = json!({
            "v": 1, "command": "send", "space_id": self.space_id, "thread_id": self.thread_id,
            "request_id": request_id, "text": text,
        });
        let uri = format!("/api/v1/spaces/{}/commands", self.space_id);
        let (status, ack) = self.http("POST", &uri, Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{ack}");
    }

    /// The chat when no turn of it is at work or due.
    async fn chat_at_rest(&self, turns: usize) -> Value {
        wait_until(SOON, || {
            let chat = self
                .storage
                .get_thread_snapshot(&self.space_id, &self.thread_id);
            let runs = chat.unwrap().runs;
            runs.len() == turns && runs.iter().all(|run| run.outcome.is_some())
        })
        .await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        self.get(&format!("threads/{}", self.thread_id)).await
    }

    /// How a workflow of one step ends: the state of the step, and what the chat is told.
    async fn end_of_a_workflow(&self) -> (Value, Option<RunOutcome>) {
        self.add_agent("ada", "Ada");
        let folder = self.space_dir.join("workflows");
        std::fs::create_dir_all(&folder).unwrap();
        let step = json!({ "id": "build", "type": "agent_turn", "with": { "agent": "ada", "task": "Go" } });
        let workflow = json!({ "steps": [step] }).to_string();
        std::fs::write(folder.join("one.yaml"), workflow).unwrap();
        let started = execute_scoped_tool_with(
            &self.space_id,
            &self.space_dir,
            &"polvo".into(),
            &self.services.wiki_index,
            "run_workflow",
            &json!({ "name": "one", "input": null }),
            ScopedToolExtras {
                storage: Some(&self.storage),
                thread_id: Some(&self.thread_id),
                run_id: Some(&"run".into()),
                start_workflow: Some(&self.turns.start_workflow()),
                ..Default::default()
            },
        );
        assert!(!started.is_error, "{:?}", started.output);
        let told = || {
            let chat = self
                .storage
                .get_thread_snapshot(&self.space_id, &self.thread_id);
            let mut messages = chat.unwrap().messages.into_iter();
            messages.find(|message| message.role == MessageRole::Teammate)
        };
        wait_until(SOON, || told().is_some()).await;
        let runs = format!("workflows/runs?origin_thread_id={}", self.thread_id);
        let state = self.get(&runs).await["runs"][0]["steps"][0]["state"].clone();
        (state, told().unwrap().step_outcome)
    }
}

/// A chat whose first turn has lost a command, with a second message that waited behind it.
async fn two_messages(sandbox_gone: bool) -> Fixture {
    let gate = Arc::new(Semaphore::new(0));
    let fx = Fixture::with_runtime(Arc::new(LosesOneCommand {
        sandbox_gone,
        gate: gate.clone(),
    }));
    fx.say("q1", "First").await;
    fx.say("q2", "Second").await;
    gate.add_permits(1);
    fx
}

/// What the Overview and Logs are made of, for each turn: the outcome and the error code.
async fn shown(fx: &Fixture) -> Vec<(Value, Value)> {
    let activity = fx.get("activity?since=2020-01-01T00:00:00.000Z").await;
    let mut shown = Vec::new();
    for turn in activity["turns"].as_array().unwrap() {
        let run_id = turn["run_id"].as_str().unwrap();
        let trace = fx.get(&format!("runs/{run_id}/trace")).await;
        assert_eq!(trace["turn"]["outcome"], turn["outcome"], "{trace}");
        let error = trace["turn"]["error"]["code"].clone();
        shown.push((turn["outcome"].clone(), error));
    }
    shown
}

#[tokio::test]
async fn a_turn_that_lost_one_command_and_answered_has_succeeded() {
    let fx = two_messages(false).await;

    // What waited goes, as after any turn that did its work.
    let chat = fx.chat_at_rest(2).await;
    assert_eq!(chat["queued"], json!([]));
    let succeeded = (json!("succeeded"), Value::Null);
    assert_eq!(shown(&fx).await, [succeeded.clone(), succeeded]);
    let messages = chat["messages"].as_array().unwrap();
    assert_eq!(messages.last().unwrap()["text"], ANSWER);

    let done = (json!("done"), Some(RunOutcome::Succeeded));
    assert_eq!(fx.end_of_a_workflow().await, done);
}

#[tokio::test]
async fn a_turn_whose_sandbox_is_gone_ends_as_lost() {
    let fx = two_messages(true).await;

    let chat = fx.chat_at_rest(1).await;
    assert_eq!(chat["queued"][0]["text"], "Second");
    let lost = (json!("sandbox_lost"), json!("sandbox_lost"));
    assert_eq!(shown(&fx).await, [lost]);

    let failed = (json!("failed"), Some(RunOutcome::Failed));
    assert_eq!(fx.end_of_a_workflow().await, failed);
}
