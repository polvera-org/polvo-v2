//! One turn as a trace.

mod support;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::body::Body;
use http::{Request, StatusCode, header};
use polvo::runtime::{Runtime, RuntimeEvent, TurnRequest};
use polvo::spaces::schema::{bootstrap_space, load_and_validate_space};
use polvo::types::{
    CostProvenance, MessageRole, RunError, RunId, RunOutcome, RunState, RunTrace, SpaceId,
    TraceLeftOut, UsageRecord,
};
use serde_json::{Value, json};
use support::{Fixture, wait_until};
use tokio::sync::mpsc;
use tower::ServiceExt;

const SOON: Duration = Duration::from_secs(20);

fn uri(space_id: &SpaceId, run_id: &RunId) -> String {
    format!("/api/v1/spaces/{space_id}/runs/{run_id}/trace")
}

async fn trace(fx: &Fixture, run_id: &RunId) -> (RunTrace, Value) {
    let (status, body) = fx.http("GET", &uri(&fx.space_id, run_id), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    (serde_json::from_value(body.clone()).unwrap(), body)
}

/// Queues a turn of the owner in the fixture's chat.
fn queue(fx: &Fixture, text: &str) -> RunId {
    let request = uuid::Uuid::new_v4().to_string().into();
    fx.storage
        .enqueue_send(&fx.space_id, "owner", &request, &fx.thread_id, text, "hash")
        .unwrap()
        .ack
        .run_id
}

/// Sends a message of the owner and waits for the end of its turn.
async fn turn(fx: &Fixture, text: &str) -> RunId {
    let command = json!({
        "command": "send", "v": 1, "space_id": fx.space_id, "thread_id": fx.thread_id,
        "request_id": uuid::Uuid::new_v4().to_string(), "text": text,
    });
    let uri = format!("/api/v1/spaces/{}/commands", fx.space_id);
    let (status, body) = fx.http("POST", &uri, Some(command)).await;
    assert!(status.is_success(), "{body}");
    let run_id: RunId = body["run_id"].as_str().unwrap().into();
    ended(fx, &run_id).await;
    run_id
}

async fn ended(fx: &Fixture, run_id: &RunId) {
    wait_until(SOON, || {
        fx.storage
            .get_run_end(&fx.space_id, run_id)
            .unwrap()
            .is_some()
    })
    .await;
}

fn tool_event(fx: &Fixture, run_id: &RunId, kind: &str, data: Value) {
    fx.storage
        .record_simple_event(&fx.space_id, &fx.thread_id, Some(run_id), kind, &data)
        .unwrap();
}

#[tokio::test]
async fn a_turn_and_the_one_it_gave_to_a_teammate_read_as_traces() {
    let fx = Fixture::new(10);
    fx.add_agent("ada", "Ada");
    let run_id = turn(&fx, "delegate to ada: Review it").await;

    let (read, body) = trace(&fx, &run_id).await;
    assert_eq!(read.turn.id, run_id);
    assert_eq!(read.turn.agent_id, "polvo".into());
    assert_eq!(read.turn.outcome, Some(RunOutcome::Succeeded));
    assert!(read.turn.started_at.is_some() && read.turn.finished_at.is_some());
    assert_eq!(read.turn.input_tokens, Some(42));

    let roles: Vec<_> = read.messages.iter().map(|m| m.message.role).collect();
    assert_eq!(roles, [MessageRole::User, MessageRole::Assistant]);
    assert_eq!(read.messages[0].message.text, "delegate to ada: Review it");
    let names: Vec<_> = read.tools.iter().map(|t| t.call.name.as_str()).collect();
    assert_eq!(names, ["inspect_workspace", "delegate_task"]);
    assert_eq!(read.tools[1].call.input["agent"], "ada");
    assert!(read.tools.iter().all(|t| t.call.finished_at.is_some()));

    assert_eq!(read.usage.len(), 1);
    assert_eq!(read.usage[0].model, "scripted-v1");
    assert_eq!(read.usage[0].output_tokens, 24);
    assert_eq!(read.usage[0].cost_provenance, CostProvenance::Reported);
    assert_eq!(read.left_out, TraceLeftOut::default());
    // Flat: nothing is nested under `message`, `call` or `turn`, and nothing says it was cut.
    assert_eq!(body["messages"][0]["role"], "user");
    assert!(body["tools"][0].get("cut").is_none(), "{body}");

    assert_eq!(read.teammate_turns.len(), 1);
    let given = &read.teammate_turns[0];
    assert_eq!(given.title, "Review it");
    assert_eq!(given.turn.agent_id, "ada".into());
    assert_eq!(body["teammate_turns"][0]["id"], given.turn.id.as_str());

    ended(&fx, &given.turn.id).await;
    let (child, _) = trace(&fx, &given.turn.id).await;
    assert_eq!(child.turn.thread_id, given.turn.thread_id);
    assert_eq!(child.messages[0].message.role, MessageRole::Teammate);
    assert!(child.teammate_turns.is_empty());
}

/// Two tool calls, of which one fails and one ends after the reply, two answers of a model, and
/// then the turn fails.
struct Failing;

#[async_trait]
impl Runtime for Failing {
    async fn run_turn(&self, req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>) {
        let start = |id: &str| RuntimeEvent::ToolStarted {
            tool_call_id: id.to_string(),
            name: "shell".to_string(),
            input: json!({ "command": id }),
        };
        let finish = |id: &str, is_error| RuntimeEvent::ToolFinished {
            tool_call_id: id.to_string(),
            is_error,
            output: format!("{id} ended"),
            images: Vec::new(),
        };
        let usage = |number: u64| {
            RuntimeEvent::UsageRecorded(Box::new(UsageRecord {
                dedupe_key: format!("{}:{number}", req.run_id),
                space_id: req.space_id.clone(),
                agent_id: req.agent_id.clone(),
                thread_id: req.thread_id.clone(),
                run_id: req.run_id.clone(),
                provider: "p".to_string(),
                account_alias: "work".to_string(),
                served_model: format!("model-{number}"),
                input_tokens: number,
                output_tokens: 1,
                cache_read_tokens: 2,
                cache_write_tokens: 3,
                cost_nanousd: None,
                cost_provenance: "unknown".to_string(),
                created_at: format!("2026-12-24T10:00:0{number}.000Z"),
            }))
        };
        for event in [
            RuntimeEvent::RunStarted,
            start("slow"),
            start("broken"),
            finish("broken", true),
            RuntimeEvent::MessageCreated {
                message_id: "msg_reply".to_string(),
                text: String::new(),
            },
            RuntimeEvent::MessageCompleted {
                message_id: "msg_reply".to_string(),
                text: "Half done".to_string(),
            },
            usage(1),
            usage(2),
            finish("slow", false),
            RuntimeEvent::RunFinished {
                outcome: RunOutcome::Failed,
                error: Some(RunError {
                    code: "turn_failed".to_string(),
                    message: "The model is gone".to_string(),
                }),
            },
        ] {
            sink.send(event).await.unwrap();
        }
    }

    async fn cancel(&self, _: &RunId) {}
}

#[tokio::test]
async fn a_failed_turn_says_why_and_keeps_what_it_did() {
    let fx = Fixture::with_runtime(Arc::new(Failing));
    let run_id = turn(&fx, "Go").await;
    let (read, body) = trace(&fx, &run_id).await;

    assert_eq!(read.turn.status, RunState::Failed);
    assert_eq!(read.turn.error.unwrap().message, "The model is gone");
    assert_eq!(read.messages[1].message.text, "Half done");
    let calls: Vec<_> = read
        .tools
        .iter()
        .map(|t| (t.call.tool_call_id.as_str(), t.call.is_error))
        .collect();
    assert_eq!(calls, [("slow", Some(false)), ("broken", Some(true))]);
    assert_eq!(read.tools[0].call.output.as_deref(), Some("slow ended"));
    let models: Vec<_> = read.usage.iter().map(|u| u.model.as_str()).collect();
    assert_eq!(models, ["model-1", "model-2"]);
    assert_eq!(read.usage[0].cost_provenance, CostProvenance::Unknown);
    assert!(body["usage"][0].get("cost_nanousd").is_none(), "{body}");
    let used = read.used.unwrap();
    assert_eq!(used.models, models);
    assert_eq!((used.input_tokens, used.output_tokens), (3, 2));
    assert_eq!((used.cache_read_tokens, used.cache_write_tokens), (4, 6));
    assert_eq!((used.cost_nanousd, used.without_cost), (None, 2));
    assert!(body["used"].get("cost_nanousd").is_none(), "{body}");
}

#[tokio::test]
async fn a_turn_that_a_restart_cut_off_has_its_open_tool_call() {
    let fx = Fixture::new(0);
    let run_id = queue(&fx, "Go");
    fx.storage
        .record_run_started(&fx.space_id, &fx.thread_id, &run_id)
        .unwrap();
    let call = json!({ "tool_call_id": "t", "name": "shell", "input": {} });
    tool_event(&fx, &run_id, "tool.started", call);
    fx.storage.mark_interrupted_on_startup().unwrap();

    let (read, _) = trace(&fx, &run_id).await;
    assert_eq!(read.turn.outcome, Some(RunOutcome::Interrupted));
    assert_eq!(read.turn.error.unwrap().code, "server_restarted");
    assert_eq!(read.tools[0].call.finished_at, None);
    assert!(read.usage.is_empty() && read.used.is_none());
}

#[tokio::test]
async fn a_trace_is_refused_without_a_login_and_outside_its_space() {
    let fx = Fixture::new(0);
    let run_id = queue(&fx, "Go");

    // A second space of the same server.
    let dir = fx.tmp.path().join("other");
    bootstrap_space(&dir, "Other").unwrap();
    let yaml = load_and_validate_space(&dir, &"pending".into())
        .unwrap()
        .space_yaml;
    let (other, _) = fx
        .storage
        .register_or_open_space(
            &dir.to_string_lossy(),
            &yaml.id,
            &yaml.title,
            &yaml.main_agent,
            &yaml.default_model,
        )
        .unwrap();

    for (space_id, run_id, code) in [
        (&other.id, &run_id, "run_not_found"),
        (&fx.space_id, &"run_nope".into(), "run_not_found"),
        (&"space_nope".into(), &run_id, "space_not_found"),
    ] {
        let (status, body) = fx.http("GET", &uri(space_id, run_id), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
        assert_eq!(body["error"]["code"], code);
    }

    let request = Request::builder()
        .uri(uri(&fx.space_id, &run_id))
        .header(header::HOST, "127.0.0.1:4141")
        .body(Body::empty())
        .unwrap();
    let response = fx.app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_long_turn_keeps_its_end_and_says_what_it_left_out() {
    let fx = Fixture::new(0);
    let run_id = queue(&fx, "Go");
    let long = "é".repeat(2_000);
    let failure = format!("error[E0308]: mismatched types\n{long}");
    for number in 0..501 {
        let id = format!("t{number}");
        let started = json!({ "tool_call_id": id, "name": "shell", "input": { "n": number } });
        tool_event(&fx, &run_id, "tool.started", started);
        let failed = number == 500;
        let output = if failed { &failure } else { &long };
        let finished = json!({ "tool_call_id": id, "is_error": failed, "output": output });
        tool_event(&fx, &run_id, "tool.finished", finished);
        let usage = UsageRecord {
            dedupe_key: id,
            space_id: fx.space_id.clone(),
            agent_id: "polvo".into(),
            thread_id: fx.thread_id.clone(),
            run_id: run_id.clone(),
            provider: "p".to_string(),
            account_alias: "work".to_string(),
            served_model: format!("model-{number}"),
            input_tokens: 1,
            output_tokens: 1,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
            // The first one, which is left out, is the only estimate. The last one has no price.
            cost_nanousd: (!failed).then_some(10_000_000),
            cost_provenance: match number {
                0 => "estimated",
                500 => "unknown",
                _ => "reported",
            }
            .to_string(),
            created_at: format!("2026-12-24T10:00:00.{number:03}Z"),
        };
        fx.storage.record_usage_deduped(&usage).unwrap();
    }

    let (read, body) = trace(&fx, &run_id).await;
    assert!(body.to_string().len() < 2 * 1024 * 1024);
    assert_eq!((read.tools.len(), read.left_out.tools), (500, 1));
    assert_eq!((read.usage.len(), read.left_out.usage), (500, 1));
    assert_eq!(read.usage[0].model, "model-1");
    assert_eq!(read.usage[499].model, "model-500");
    // The sum is of the whole turn, not of the part that is here.
    let used = read.used.unwrap();
    assert_eq!(used.models.len(), 501);
    assert_eq!((used.input_tokens, used.output_tokens), (501, 501));
    assert_eq!(used.cost_nanousd, Some(5_000_000_000));
    assert!(used.estimated);
    assert_eq!(used.without_cost, 1);
    // The call that failed is whole. The room is used up before the earliest calls, which keep
    // their name and times.
    let last = &read.tools[499];
    assert!(!last.cut);
    assert_eq!(last.call.input["n"], 500);
    assert_eq!(last.call.is_error, Some(true));
    assert_eq!(last.call.output.as_deref(), Some(failure.as_str()));
    let first = &read.tools[0];
    assert_eq!(first.call.tool_call_id, "t1");
    assert!(first.cut);
    assert_eq!(first.call.input, Value::Null);
    assert_eq!(first.call.output.as_deref(), Some("…"));
    assert!(first.call.finished_at.is_some());
}

#[tokio::test]
async fn the_message_that_asked_takes_its_room_first() {
    // A message is cut between two characters, and leaves no room for the tool calls.
    let fx = Fixture::new(0);
    let run_id = queue(&fx, &"é".repeat(600_000));
    let started = json!({ "tool_call_id": "t", "name": "shell", "input": { "a": 1 } });
    tool_event(&fx, &run_id, "tool.started", started);
    let (read, _) = trace(&fx, &run_id).await;
    assert!(read.messages[0].cut);
    assert_eq!(read.messages[0].message.text.len(), 1024 * 1024 + "…".len());
    assert!(read.tools[0].cut);

    // It is whole when a newer message does not fit beside it.
    let fx = Fixture::new(0);
    let asked = "é".repeat(300_000);
    let run_id = queue(&fx, &asked);
    let (space_id, thread_id) = (&fx.space_id, &fx.thread_id);
    fx.storage
        .record_assistant_message_created(space_id, thread_id, &run_id, "msg_reply", "")
        .unwrap();
    fx.storage
        .record_message_completed(space_id, thread_id, &run_id, "msg_reply", &asked)
        .unwrap();
    let (read, _) = trace(&fx, &run_id).await;
    assert!(!read.messages[0].cut);
    assert_eq!(read.messages[0].message.text, asked);
    assert!(read.messages[1].cut);
}
