//! Polvo's own events: every space has their extension from the start, and an event that Polvo
//! raises starts a workflow by the same rules as one that a service sent.

mod support;

use std::time::Duration;

use chrono::{SecondsFormat, Utc};
use http::StatusCode;
use polvo::extensions::{ReceivedEvent, write_built_in};
use polvo::runtime::team_tools::{DelegatedTask, WorkflowCall};
use polvo::turns::TurnHooks;
use polvo::types::ThreadId;
use polvo::workflows::{MAX_EVENT_RUNS_PER_HOUR, TURN_HOOKS, dispatch_events, raise_event};
use rusqlite::Connection;
use sandcrab_workflow::{RunFilter, RunRecord, RunState};
use serde_json::{Value, json};
use support::{Fixture, wait_until};

const SOON: Duration = Duration::from_secs(60);
const ANSWER: &str = "steps: [{ id: answer, type: agent_turn, with: { chat: origin } }]";
const TASK_DONE: &str = "/polvo/events/polvo.task-done/workflows/answer";

fn fixture() -> Fixture {
    let fx = Fixture::new(5);
    write_built_in(&fx.services.data_dir).unwrap();
    write(&fx, ANSWER);
    fx
}

fn write(fx: &Fixture, workflow: &str) {
    let dir = fx.space_dir.join("workflows");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("answer.yaml"), workflow).unwrap();
}

async fn call(fx: &Fixture, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
    let uri = format!("/api/v1/spaces/{}/extensions{path}", fx.space_id);
    fx.http(method, &uri, body).await
}

async fn ok(fx: &Fixture, method: &str, path: &str, body: Option<Value>) -> Value {
    let (status, answer) = call(fx, method, path, body).await;
    assert_eq!(status, StatusCode::OK, "{method} {path}: {answer}");
    answer
}

/// The owner reads the workflow and turns it on for a task that is done.
async fn turn_on(fx: &Fixture) -> Value {
    let read = ok(fx, "GET", &format!("{TASK_DONE}?agent_id=polvo"), None).await;
    let body = json!({ "agent_id": "polvo", "sha256": read["sha256"] });
    ok(fx, "PUT", TASK_DONE, Some(body)).await
}

fn task_done(id: &str, task: &str) -> ReceivedEvent {
    ReceivedEvent {
        event: "polvo.task-done".parse().unwrap(),
        id: id.to_string(),
        conversation: task.to_string(),
        from: "owner".to_string(),
        text: format!("The task {task} is done"),
        data: json!({ "task": task }),
        restricted: false,
    }
}

fn raise(fx: &Fixture, event: &ReceivedEvent) -> bool {
    raise_event(&fx.turns, &fx.space_id, event).unwrap()
}

fn db(fx: &Fixture) -> Connection {
    Connection::open(fx.services.data_dir.join("polvo.sqlite3")).unwrap()
}

/// How many events are in this state.
fn count(fx: &Fixture, state: &str) -> usize {
    let sql = "SELECT COUNT(*) FROM received_events WHERE state = ?1";
    db(fx).query_row(sql, [state], |row| row.get(0)).unwrap()
}

fn runs(fx: &Fixture) -> Vec<RunRecord> {
    let engine = fx.turns.workflows().unwrap();
    let mut runs = engine.runs(&RunFilter::default()).unwrap();
    runs.reverse();
    runs
}

#[tokio::test]
async fn every_space_has_polvos_own_events_and_keeps_them() {
    let fx = fixture();
    let listed = ok(&fx, "GET", "", None).await;
    let extensions = listed["extensions"].as_array().unwrap();
    assert_eq!(
        *extensions.iter().find(|one| one["id"] == "polvo").unwrap(),
        json!({
            "id": "polvo", "title": "Polvo", "state": "connected",
            "credentials": [], "settings": [], "actions": [],
            "events": [{ "name": "polvo.task-done", "description": "A task of this space moved to done." }],
            "takes_webhooks": false, "has_schedules": true, "removable": false, "events_stuck": false,
        })
    );
    // No service sends them, so there is no address and nobody to allow.
    let events = ok(&fx, "GET", "/polvo/events", None).await;
    assert_eq!(events["senders"], json!([]));

    // Closed to everyone, it would drop them all.
    let close = json!({ "open_to_everyone": false });
    for (method, path, body) in [
        ("DELETE", "/polvo", None),
        ("PUT", "/polvo", Some(json!({}))),
        ("PATCH", "/polvo/events", Some(close)),
    ] {
        let (status, answer) = call(&fx, method, path, body).await;
        assert_eq!(status, StatusCode::CONFLICT, "{answer}");
        assert_eq!(answer["error"]["code"], "always_connected");
    }
    assert_eq!(ok(&fx, "GET", "", None).await, listed);
    assert_eq!(ok(&fx, "GET", "/polvo/events", None).await, events);
    assert_eq!(events["open_to_everyone"], true);

    // Another space has its own, and an event that Polvo does not have is refused.
    let body = json!({ "root_path": fx.tmp.path().join("other"), "name": "Other" });
    let (_, other) = fx.http("POST", "/api/v1/spaces", Some(body)).await;
    let id = other["id"].as_str().unwrap();
    let uri = format!("/api/v1/spaces/{id}/extensions/polvo/events");
    assert_eq!(fx.http("GET", &uri, None).await.0, StatusCode::OK);
    let unknown = "/polvo/events/polvo.nothing/workflows/answer?agent_id=polvo";
    let (_, answer) = call(&fx, "GET", unknown, None).await;
    assert_eq!(answer["error"]["code"], "invalid_event");
}

#[tokio::test]
async fn an_event_of_polvo_starts_its_approved_workflow_once_in_a_chat_with_the_outside_mark() {
    let fx = fixture();
    let on = turn_on(&fx).await;
    assert_eq!(on["subscriptions"][0]["state"], "approved");
    // What the agents reach has no extension: Polvo's own has no action.
    let read = ok(&fx, "GET", &format!("{TASK_DONE}?agent_id=polvo"), None).await;
    assert_eq!(read["extensions"], json!([]));

    // Raised before the worker runs, as before a restart.
    assert!(raise(&fx, &task_done("1", "ship")));
    assert!(!raise(&fx, &task_done("1", "ship")));
    tokio::spawn(dispatch_events(fx.turns.clone()));
    assert!(raise(&fx, &task_done("2", "ship")));
    wait_until(SOON, || count(&fx, "done") == 2).await;
    assert!(!raise(&fx, &task_done("1", "ship")));

    let runs = runs(&fx);
    let ids: Vec<_> = runs.iter().map(|run| &run.input["id"]).collect();
    assert_eq!(ids, ["1", "2"]);
    assert!(runs.iter().all(|run| run.state == RunState::Done));
    assert_eq!(runs[0].origin, runs[1].origin);
    let status = ok(&fx, "GET", "/polvo/events", None).await;
    assert!(status["last_event_at"].is_string());
    assert_eq!(status["senders"], json!([]));

    // Its chat may do no more than one that Slack started.
    let origin = runs[0].origin.as_ref().unwrap();
    let chat: ThreadId = origin.strip_prefix("event:").unwrap().into();
    assert!(fx.storage.is_outside_chat(&fx.space_id, &chat).unwrap());
    let TurnHooks {
        delegate,
        start_workflow,
        ..
    } = TURN_HOOKS;
    let caller = "polvo".into();
    let task = DelegatedTask {
        space_id: &fx.space_id,
        thread_id: &chat,
        run_id: &"any".into(),
        caller: &caller,
        agent: &caller,
        task: "Do it",
        artifact: None,
    };
    let refused = delegate(&fx.turns, task).unwrap_err().to_string();
    assert!(refused.contains("from outside"), "{refused}");
    let workflow = WorkflowCall {
        space_id: &fx.space_id,
        caller: &caller,
        thread_id: &chat,
        name: "answer",
        input: &Value::Null,
    };
    let refused = start_workflow(&fx.turns, workflow).unwrap_err().to_string();
    assert!(refused.contains("from outside"), "{refused}");
}

#[tokio::test]
async fn an_event_of_polvo_waits_for_the_approval_and_counts_for_the_limit_per_hour() {
    let fx = fixture();
    turn_on(&fx).await;
    write(&fx, &format!("{ANSWER}\n"));
    tokio::spawn(dispatch_events(fx.turns.clone()));
    assert!(raise(&fx, &task_done("1", "ship")));
    // One of another conversation that nothing is on for ends, so the worker has looked at both.
    let mut other = task_done("2", "test");
    other.event = "polvo.other".parse().unwrap();
    assert!(raise(&fx, &other));
    wait_until(SOON, || count(&fx, "done") == 1).await;
    assert_eq!(count(&fx, "accepted"), 1);
    assert!(runs(&fx).is_empty());

    turn_on(&fx).await;
    wait_until(SOON, || count(&fx, "done") == 2).await;
    assert_eq!(runs(&fx).len(), 1);

    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    for n in 1..MAX_EVENT_RUNS_PER_HOUR {
        let sql = "INSERT INTO event_runs SELECT MIN(id), ?1, ?2 FROM received_events";
        db(&fx).execute(sql, (format!("w{n}"), &now)).unwrap();
    }
    assert!(raise(&fx, &task_done("3", "ship")));
    wait_until(SOON, || count(&fx, "done") == 3).await;
    assert_eq!(runs(&fx).len(), 1);
    let status = ok(&fx, "GET", "/polvo/events", None).await;
    assert!(status["paused_until"].is_string());
}

#[tokio::test]
async fn only_events_of_polvo_are_raised_and_only_in_a_space_that_exists() {
    let fx = fixture();
    let mut slack = task_done("1", "ship");
    slack.event = "slack.mention".parse().unwrap();
    assert!(raise_event(&fx.turns, &fx.space_id, &slack).is_err());
    let gone = raise_event(&fx.turns, &"gone".into(), &task_done("1", "ship"));
    assert!(!gone.unwrap());
    assert_eq!(count(&fx, "accepted"), 0);
}

/// Saved, it would be tried again for ever and hold back its conversation.
#[tokio::test]
async fn an_event_that_could_never_start_work_is_refused_and_not_saved() {
    let fx = fixture();
    let good = || task_done("1", "ship");
    let bad = [
        (
            "empty `from`",
            ReceivedEvent {
                from: " ".into(),
                ..good()
            },
        ),
        (
            "empty `id`",
            ReceivedEvent {
                id: String::new(),
                ..good()
            },
        ),
        (
            "`conversation` longer",
            ReceivedEvent {
                conversation: "x".repeat(257),
                ..good()
            },
        ),
        (
            "invisible characters in `from`",
            ReceivedEvent {
                from: "own\u{200B}er".into(),
                ..good()
            },
        ),
        (
            "no allowlist",
            ReceivedEvent {
                restricted: true,
                ..good()
            },
        ),
        (
            "larger than 64 KiB",
            ReceivedEvent {
                text: "x".repeat(64 * 1024),
                ..good()
            },
        ),
    ];
    for (why, event) in bad {
        let refused = raise_event(&fx.turns, &fx.space_id, &event).unwrap_err();
        assert!(refused.to_string().contains(why), "{why}: {refused}");
    }
    assert_eq!(count(&fx, "accepted"), 0);

    // The title of a task can hold anything.
    let text = "Ship\u{0} it\u{1b}[2J\n".to_string();
    assert!(raise(&fx, &ReceivedEvent { text, ..good() }));
    let sql = "SELECT event_json FROM received_events";
    let saved: String = db(&fx).query_row(sql, [], |row| row.get(0)).unwrap();
    let saved: ReceivedEvent = serde_json::from_str(&saved).unwrap();
    assert_eq!(saved.text, "Ship it[2J\n");
}
