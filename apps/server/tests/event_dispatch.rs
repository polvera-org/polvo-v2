//! From a signed webhook request to a workflow run: who may start one, in which order the runs
//! of a conversation go, and what a restart and the limit per hour do.

mod support;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use chrono::{SecondsFormat, TimeDelta, Utc};
use http::StatusCode;
use polvo::delegation::{MAX_ACTIVE_TEAMMATE_TURNS, MAX_OUTSIDE_TURNS};
use polvo::extensions::ReceivedEvent;
use polvo::runtime::ScriptedRuntime;
use polvo::runtime::team_tools::DelegatedTask;
use polvo::storage::Storage;
use polvo::turns::Turns;
use polvo::types::ThreadId;
use polvo::workflows::{
    self, MAX_EVENT_RUNS_PER_HOUR, TURN_HOOKS, approved_workflow, dispatch_events,
};
use rusqlite::Connection;
use sandcrab_workflow::{Engine, RunFilter, RunRecord, RunState};
use serde_json::{Value, json};
use support::{
    Fixture, connect_echo, hmac_sha256, install_echo, signature, signed_request, wait_until,
};
use tokio::sync::Mutex;
use tokio::task::JoinHandle;
use tower::ServiceExt;

/// Long, since each run waits for many disk syncs, which are slow while others write.
const SOON: Duration = Duration::from_secs(60);
const SECRET: &str = "made-up-signing-secret";
const ANSWER: &str = "steps: [{ id: answer, type: agent_turn, with: { chat: origin } }]";

/// The event `id` in a conversation. The body of a request is what `receive` answers.
fn event(id: &str, conversation: &str, from: &str) -> Value {
    json!({
        "event": "slack.mention", "id": id, "conversation": conversation, "from": from,
        "text": format!("Text of {id}"), "data": { "channel": "C1" },
    })
}

/// It starts in its own folder, and the stand-in for the sandbox lets it write there.
const HOLDS_SLOW: &str = "import json, os, sys, time
body = json.load(sys.stdin)['body']
if 'slow' in body:
    open('started', 'w').close()
    while not os.path.exists('go'):
        time.sleep(0.01)
print(body)
";

/// The server has two places for `receive`, and all tests of this file are one server. A test that
/// needs both holds this, or two such tests would wait for each other.
static BOTH_PLACES: Mutex<()> = Mutex::const_new(());

/// The folder of an extension whose `receive` holds slow requests.
struct Held(PathBuf);

impl Held {
    async fn started(&self) {
        wait_until(SOON, || self.0.join("started").exists()).await;
    }

    fn let_go(&self) {
        std::fs::write(self.0.join("go"), "").unwrap();
    }
}

struct Slack {
    fx: Fixture,
    path: String,
}

impl Slack {
    /// A space that connected Slack, allowed U1 and turned `answer` on for a mention. Nothing
    /// works on its events until [`Slack::dispatch`].
    async fn new(delay_ms: u64) -> Self {
        let fx = Fixture::new(delay_ms);
        // Its extension stays unused by most tests, and the stand-in for the sandbox is set.
        install_echo(&fx, "cat");
        let dir = fx.services.data_dir.join("extensions/slack");
        std::fs::create_dir_all(&dir).unwrap();
        let manifest = "api: 0
title: Slack
credentials: [{ key: secret, label: Signing secret }]
webhook: { signing: slack-v0, secret: secret }
events: { mention: { description: Someone mentions the bot }, dm: { description: Someone writes to it } }
receive: { run: [python3, receive.py] }
";
        std::fs::write(dir.join("extension.yaml"), manifest).unwrap();
        let receive = "import json, sys\nprint(json.load(sys.stdin)['body'])\n";
        std::fs::write(dir.join("receive.py"), receive).unwrap();
        // The same with another name, for a second connection.
        let github = fx.services.data_dir.join("extensions/github");
        std::fs::create_dir_all(&github).unwrap();
        std::fs::write(github.join("extension.yaml"), manifest).unwrap();
        std::fs::write(github.join("receive.py"), receive).unwrap();
        let slack = Self {
            fx,
            path: String::new(),
        };
        let secret = json!({ "credentials": { "secret": SECRET } });
        slack.call("PUT", "", Some(secret)).await;
        let storage = &slack.fx.storage;
        let token = storage.webhook_token(&slack.fx.space_id, &"slack".parse().unwrap());
        let path = format!("/webhooks/{}", token.unwrap().unwrap());
        slack.call("PUT", "/allowlist/U1", None).await;
        slack.turn_on("answer", ANSWER).await;
        Self { path, ..slack }
    }

    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> Value {
        let uri = format!("/api/v1/spaces/{}/extensions/slack{path}", self.fx.space_id);
        let (status, answer) = self.fx.http(method, &uri, body).await;
        assert_eq!(status, StatusCode::OK, "{method} {path}: {answer}");
        answer
    }

    fn write(&self, workflow: &str, text: &str) {
        let dir = self.fx.space_dir.join("workflows");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{workflow}.yaml")), text).unwrap();
    }

    /// The owner reads the file and approves it.
    async fn approve(&self, workflow: &str) {
        let path = format!("/events/slack.mention/workflows/{workflow}");
        let read = self
            .call("GET", &format!("{path}?agent_id=polvo"), None)
            .await;
        let body = json!({ "agent_id": "polvo", "sha256": read["sha256"] });
        self.call("PUT", &path, Some(body)).await;
    }

    async fn turn_on(&self, workflow: &str, text: &str) {
        self.write(workflow, text);
        self.approve(workflow).await;
    }

    async fn status(&self) -> Value {
        self.call("GET", "/events", None).await
    }

    /// Slack sends a request that it signed `ago` seconds ago.
    async fn send_signed(&self, body: &str, ago: i64) {
        self.send_to(&self.path, body, ago).await;
    }

    async fn send_to(&self, path: &str, body: &str, ago: i64) {
        let time = Utc::now().timestamp() - ago;
        let signed = signature(SECRET, time, body.as_bytes());
        let request = signed_request(path, time, &signed, Body::from(body.to_string()));
        let answer = self.fx.app.clone().oneshot(request).await.unwrap();
        assert_eq!(answer.status(), StatusCode::OK);
    }

    async fn send(&self, event: &Value) {
        self.send_signed(&event.to_string(), 0).await;
    }

    /// Makes `receive` of an extension hold the requests with "slow" in them until
    /// [`Held::let_go`].
    fn hold_slow(&self, extension: &str) -> Held {
        let dir = self.fx.services.data_dir.join("extensions").join(extension);
        std::fs::write(dir.join("receive.py"), HOLDS_SLOW).unwrap();
        Held(dir)
    }

    /// The space connects `github`. Returns the path of its webhook.
    async fn connect_github(&self) -> String {
        let uri = format!("/api/v1/spaces/{}/extensions/github", self.fx.space_id);
        let secret = json!({ "credentials": { "secret": SECRET } });
        let (status, answer) = self.fx.http("PUT", &uri, Some(secret)).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        let storage = &self.fx.storage;
        let token = storage.webhook_token(&self.fx.space_id, &"github".parse().unwrap());
        format!("/webhooks/{}", token.unwrap().unwrap())
    }

    fn dispatch(&self) -> JoinHandle<()> {
        tokio::spawn(dispatch_events(self.fx.turns.clone()))
    }

    fn db(&self) -> Connection {
        Connection::open(self.fx.services.data_dir.join("polvo.sqlite3")).unwrap()
    }

    /// The states of the saved requests, in the order they came.
    fn states(&self) -> Vec<String> {
        let db = self.db();
        let mut rows = db
            .prepare("SELECT state FROM received_events ORDER BY id")
            .unwrap();
        let rows = rows.query_map([], |row| row.get(0)).unwrap();
        rows.collect::<Result<_, _>>().unwrap()
    }

    async fn all_done(&self, count: usize) {
        wait_until(SOON, || self.states() == vec!["done"; count]).await;
    }

    /// The runs in the order they started.
    fn runs(&self) -> Vec<RunRecord> {
        runs_in(&self.fx.turns.workflows().unwrap())
    }

    /// The workflow and the event of each run, in the order they started.
    fn started(&self) -> Vec<String> {
        named(&self.runs())
    }

    /// How many turns of teammates hold a place in the space.
    fn at_work(&self) -> usize {
        let count = (self.fx.storage).count_active_teammate_turns(&self.fx.space_id);
        count.unwrap()
    }

    /// The owner's agent gives a teammate a task, which takes a place.
    fn delegate(&self) {
        let task = DelegatedTask {
            space_id: &self.fx.space_id,
            thread_id: &self.fx.thread_id,
            run_id: &"owner-run".into(),
            caller: &"polvo".into(),
            agent: &"polvo".into(),
            task: "The owner's own work",
            artifact: None,
        };
        (TURN_HOOKS.delegate)(&self.fx.turns, task).unwrap();
    }

    /// The same data folder after a stop of the server, as `main` opens it.
    async fn restarted(&self) -> (Turns, Arc<Engine>, JoinHandle<()>) {
        let data_dir = &self.fx.services.data_dir;
        let storage = Storage::open(&data_dir.join("polvo.sqlite3")).unwrap();
        storage.mark_interrupted_on_startup().unwrap();
        let runtime = Arc::new(ScriptedRuntime::new(5));
        let turns = Turns::new(storage, runtime, TURN_HOOKS, data_dir.clone());
        let engine = workflows::open(&turns, data_dir).unwrap();
        workflows::resume(&turns).await.unwrap();
        let worker = tokio::spawn(dispatch_events(turns.clone()));
        (turns, engine, worker)
    }
}

fn runs_in(engine: &Engine) -> Vec<RunRecord> {
    let mut runs = engine.runs(&RunFilter::default()).unwrap();
    runs.reverse();
    runs
}

fn named(runs: &[RunRecord]) -> Vec<String> {
    let name = |run: &RunRecord| {
        let event = run.input["id"].as_str().unwrap();
        format!("{} {event}", run.workflow.name)
    };
    runs.iter().map(name).collect()
}

fn chat_of(run: &RunRecord) -> ThreadId {
    let origin = run.origin.as_ref().unwrap();
    origin.strip_prefix("event:").unwrap().into()
}

#[tokio::test]
async fn a_message_gets_its_run_once_and_the_next_one_goes_on_in_its_chat() {
    let slack = Slack::new(5).await;
    connect_echo(&slack.fx, true).await;
    let reply = "steps:
  - { id: answer, type: agent_turn, with: { chat: origin } }
  - { id: reply, type: action, depends_on: [answer], with: { action: echo.say } }
";
    slack.turn_on("answer", reply).await;
    let mut stream = slack.fx.open_stream(&slack.fx.space_id).await;
    slack.dispatch();

    let first = event("E1", "C1:17", "U1");
    slack.send(&first).await;
    slack.all_done(1).await;
    let run = slack.runs().remove(0);
    assert_eq!(run.state, RunState::Done);
    let read: Value = serde_json::from_str(run.steps[1].output.as_ref().unwrap()).unwrap();
    assert_eq!(read["event"]["data"], json!({ "channel": "C1" }));
    let status = slack.status().await;
    assert!(status["last_event_at"].is_string());
    assert_eq!(status["last_error"], Value::Null);
    // An open settings page is told.
    loop {
        let told = stream.next(SOON).await.unwrap().unwrap();
        if told.kind == "extensions.changed" {
            break;
        }
    }

    // Slack's own retry is signed anew. What a bot said, `receive` answers with null.
    slack.send_signed(&first.to_string(), 60).await;
    slack.send_signed("null", 0).await;
    slack.send(&event("E2", "C1:17", "U1")).await;
    slack.all_done(4).await;
    assert_eq!(slack.started(), ["answer E1", "answer E2"]);
    let runs = slack.runs();
    assert_eq!(chat_of(&runs[0]), chat_of(&runs[1]));

    // What was said stays in the chat only.
    let kept: i64 = slack
        .db()
        .query_row(
            "SELECT COUNT(*) FROM received_events WHERE body <> '' OR event_json IS NOT NULL",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(kept, 0);
}

/// A service that signs the body alone signs no time: its repeats are known by the signature, and
/// by the `id` of the event when the body differs.
#[tokio::test]
async fn an_event_signed_by_its_body_alone_starts_its_run_once() {
    let slack = Slack::new(5).await;
    let file = (slack.fx.services.data_dir).join("extensions/slack/extension.yaml");
    let manifest = std::fs::read_to_string(&file).unwrap().replace(
        "signing: slack-v0",
        "signing: hmac-sha256, signature_header: x-cal-signature-256",
    );
    std::fs::write(&file, manifest).unwrap();
    let send = async |event: &Value| {
        let body = event.to_string();
        let request = http::Request::post(&slack.path)
            .header("host", "127.0.0.1:4141")
            .header("x-cal-signature-256", hmac_sha256(SECRET, body.as_bytes()))
            .body(Body::from(body))
            .unwrap();
        let answer = slack.fx.app.clone().oneshot(request).await.unwrap();
        assert_eq!(answer.status(), StatusCode::OK);
    };
    slack.dispatch();

    let first = event("E1", "C1:17", "U1");
    send(&first).await;
    slack.all_done(1).await;
    // The same request, when its event is long done: nothing new is saved.
    send(&first).await;
    let mut retried = first.clone();
    retried["text"] = json!("The same event in another body");
    send(&retried).await;
    send(&event("E2", "C1:17", "U1")).await;
    slack.all_done(3).await;
    assert_eq!(slack.started(), ["answer E1", "answer E2"]);
}

#[tokio::test]
async fn who_is_not_allowed_starts_nothing_and_shows_in_the_settings() {
    let slack = Slack::new(5).await;
    slack.dispatch();
    slack.send(&event("E1", "C1:17", "U2")).await;
    slack.all_done(1).await;
    let refused = slack.status().await["senders"][1].clone();
    assert_eq!(refused["id"], "U2");
    assert_eq!(refused["refused"]["preview"], "Text of E1");
    assert!(slack.runs().is_empty());

    // Open to everyone, but not for a restricted event.
    let open = json!({ "open_to_everyone": true });
    slack.call("PATCH", "/events", Some(open)).await;
    let mut restricted = event("E2", "C1:18", "U3");
    restricted["restricted"] = json!(true);
    slack.send(&restricted).await;
    slack.send(&event("E3", "C1:19", "U2")).await;
    slack.all_done(3).await;
    assert_eq!(slack.started(), ["answer E3"]);
    // The owner's chat and the one of E3: a refused message starts no chat.
    let threads = slack.fx.storage.list_threads(&slack.fx.space_id).unwrap();
    assert_eq!(threads.len(), 2);
}

#[tokio::test]
async fn a_conversation_runs_every_workflow_of_a_message_before_the_next_message() {
    let slack = Slack::new(20).await;
    slack.turn_on("log", ANSWER).await;
    for id in ["E1", "E2", "E3"] {
        slack.send(&event(id, "C1:17", "U1")).await;
    }
    slack.dispatch();
    slack.all_done(3).await;
    assert_eq!(
        slack.started(),
        [
            "answer E1",
            "log E1",
            "answer E2",
            "log E2",
            "answer E3",
            "log E3"
        ]
    );
    let runs = slack.runs();
    for pair in runs.windows(2) {
        assert!(Some(&pair[1].created_at) >= pair[0].finished_at.as_ref());
    }
}

#[tokio::test]
async fn a_slow_receive_holds_its_own_connection_in_order_and_no_other_one() {
    let _places = BOTH_PLACES.lock().await;
    let slack = Slack::new(5).await;
    let github = slack.connect_github().await;
    let (of_slack, of_github) = (slack.hold_slow("slack"), slack.hold_slow("github"));
    slack.dispatch();

    let first = event("E1-slow", "C1:17", "U1");
    slack.send(&first).await;
    of_slack.started().await;
    // All of these come while `receive` reads the first: a quick one of the same conversation, and
    // the service's own repeat of the first, signed anew.
    slack.send(&event("E2", "C1:17", "U1")).await;
    slack.send_signed(&first.to_string(), 60).await;
    // Two slow ones run at once. What this one says does not matter: it only has to be read.
    slack.send_to(&github, "slow", 0).await;
    of_github.started().await;
    of_github.let_go();
    wait_until(SOON, || slack.states()[3] == "done").await;
    // And a later one of the other connection is read too.
    slack.send_to(&github, "null", 0).await;
    wait_until(SOON, || slack.states()[4] == "done").await;
    let waiting = ["received", "received", "received", "done", "done"];
    assert_eq!(slack.states(), waiting);
    assert!(slack.runs().is_empty());

    of_slack.let_go();
    slack.all_done(5).await;
    assert_eq!(slack.started(), ["answer E1-slow", "answer E2"]);
}

#[tokio::test]
async fn a_wake_up_tries_a_receive_that_could_not_run_again_while_another_one_runs() {
    let _places = BOTH_PLACES.lock().await;
    let slack = Slack::new(5).await;
    let github = slack.connect_github().await;
    let of_github = slack.hold_slow("github");
    slack.send(&event("E1", "C1:17", "U1")).await;
    slack.send_to(&github, "slow", 0).await;
    let manifest = (slack.fx.services.data_dir).join("extensions/slack/extension.yaml");
    let good = std::fs::read(&manifest).unwrap();
    std::fs::write(&manifest, "broken").unwrap();
    slack.dispatch();
    let could_not_run = || {
        let rules = (slack.fx.storage).event_rules(&slack.fx.space_id, &"slack".parse().unwrap());
        rules.unwrap().unwrap().waiting_error.is_some()
    };
    wait_until(SOON, could_not_run).await;
    of_github.started().await;

    // The owner mends the extension, and the next webhook wakes the worker.
    std::fs::write(&manifest, good).unwrap();
    slack.send(&event("E2", "C1:17", "U1")).await;
    wait_until(SOON, || slack.states() == ["done", "received", "done"]).await;
    assert_eq!(slack.started(), ["answer E1", "answer E2"]);

    of_github.let_go();
    slack.all_done(3).await;
}

#[tokio::test]
async fn a_receive_that_could_not_run_is_tried_within_a_minute_also_when_another_one_always_runs() {
    let slack = tried_within_a_minute_beside(6).await;
    assert_eq!(slack.states()[5..], ["received", "received"]);
}

#[tokio::test]
async fn a_receive_that_could_not_run_is_tried_within_a_minute_also_when_the_other_ones_end_before()
{
    tried_within_a_minute_beside(3).await;
}

/// Slack's `receive` cannot run at first, while GitHub has `others` requests to read. Nothing wakes
/// the worker, and each read of GitHub ends at the time limit of `receive`. The clock jumps to just
/// after a minute, so this takes none.
async fn tried_within_a_minute_beside(others: usize) -> Slack {
    let _places = BOTH_PLACES.lock().await;
    let slack = Slack::new(5).await;
    let github = slack.connect_github().await;
    let of_github = slack.hold_slow("github");
    slack.send(&event("E1", "C1:17", "U1")).await;
    for id in 0..others {
        slack.send_to(&github, &format!("slow {id}"), 0).await;
    }
    let manifest = (slack.fx.services.data_dir).join("extensions/slack/extension.yaml");
    let good = std::fs::read(&manifest).unwrap();
    std::fs::write(&manifest, "broken").unwrap();
    slack.dispatch();
    let could_not_run = || {
        let rules = (slack.fx.storage).event_rules(&slack.fx.space_id, &"slack".parse().unwrap());
        rules.unwrap().unwrap().waiting_error.is_some()
    };
    wait_until(SOON, could_not_run).await;
    of_github.started().await;
    std::fs::write(&manifest, good).unwrap();

    for read in 1..=4 {
        if read <= others {
            of_github.started().await;
            std::fs::remove_file(of_github.0.join("started")).unwrap();
        }
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(16)).await;
        tokio::time::resume();
        if read <= others {
            wait_until(SOON, || slack.states()[read] == "done").await;
        }
    }
    wait_until(Duration::from_secs(10), || slack.states()[0] == "done").await;
    slack
}

#[tokio::test]
async fn a_busy_conversation_does_not_hold_another_one() {
    let slack = Slack::new(60_000).await;
    slack.dispatch();
    for (id, conversation) in [("E1", "C1:1"), ("E2", "C1:1"), ("E3", "C1:2")] {
        slack.send(&event(id, conversation, "U1")).await;
    }
    wait_until(SOON, || slack.runs().len() == 2).await;
    assert_eq!(slack.started(), ["answer E1", "answer E3"]);
}

#[tokio::test]
async fn events_take_two_of_the_five_places_and_the_owners_work_finds_the_others() {
    let slack = Slack::new(60_000).await;
    // One run alone asks for more places than events may have.
    let many = "steps:
  - { id: a, type: agent_turn, with: { agent: polvo, task: Look at it } }
  - { id: b, type: agent_turn, with: { agent: polvo, task: Look at it } }
  - { id: c, type: agent_turn, with: { chat: origin } }
";
    slack.turn_on("answer", many).await;
    slack.dispatch();
    for n in 0..10 {
        let (id, conversation) = (format!("E{n}"), format!("C1:{n}"));
        slack.send(&event(&id, &conversation, "U1")).await;
    }
    wait_until(SOON, || slack.states() == ["accepted"; 10]).await;
    wait_until(SOON, || slack.at_work() == MAX_OUTSIDE_TURNS).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(slack.at_work(), MAX_OUTSIDE_TURNS);
    // The others are not started, so they are still checked before they are.
    assert_eq!(slack.runs().len(), MAX_OUTSIDE_TURNS);

    for _ in MAX_OUTSIDE_TURNS..MAX_ACTIVE_TEAMMATE_TURNS {
        slack.delegate();
    }
    assert_eq!(slack.at_work(), MAX_ACTIVE_TEAMMATE_TURNS);
}

#[tokio::test]
async fn a_turn_for_an_event_waits_while_the_owners_work_has_all_five_places() {
    let slack = Slack::new(60_000).await;
    for _ in 0..MAX_ACTIVE_TEAMMATE_TURNS {
        slack.delegate();
    }
    slack.dispatch();
    slack.send(&event("E1", "C1:1", "U1")).await;
    wait_until(SOON, || slack.runs().len() == 1).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(slack.at_work(), MAX_ACTIVE_TEAMMATE_TURNS);
}

#[tokio::test]
async fn an_event_that_waited_is_checked_again_before_it_starts() {
    let slack = Slack::new(5).await;
    let open = |open: bool| Some(json!({ "open_to_everyone": open }));
    slack.call("PATCH", "/events", open(true)).await;
    slack.call("PUT", "/allowlist/U2", None).await;
    slack.write("answer", &format!("{ANSWER}\n"));
    slack.dispatch();
    for (id, from) in [("E1", "U1"), ("E2", "U2"), ("E3", "stranger")] {
        slack.send(&event(id, &format!("C1:{id}"), from)).await;
    }
    wait_until(SOON, || slack.states() == ["accepted"; 3]).await;
    // The owner closes the door, and only then approves the file that they waited for.
    slack.call("DELETE", "/allowlist/U1", None).await;
    slack.call("PATCH", "/events", open(false)).await;
    slack.approve("answer").await;
    slack.all_done(3).await;
    assert_eq!(slack.started(), ["answer E2"]);
    let status = slack.status().await;
    let refused = |sender: &&Value| !sender["refused"].is_null();
    let mut refused: Vec<_> = (status["senders"].as_array().unwrap().iter())
        .filter(refused)
        .map(|sender| sender["id"].as_str().unwrap())
        .collect();
    refused.sort();
    assert_eq!(refused, ["U1", "stranger"]);
}

#[tokio::test]
async fn events_wait_while_a_workflow_is_not_what_the_owner_approved() {
    let slack = Slack::new(5).await;
    slack.write("answer", &format!("{ANSWER}\n"));
    slack.dispatch();
    slack.send(&event("E1", "C1:17", "U1")).await;
    slack.send(&event("E2", "C1:17", "U1")).await;
    wait_until(SOON, || slack.states() == ["accepted"; 2]).await;
    let status = slack.status().await;
    assert_eq!(status["subscriptions"][0]["state"], "changed");
    assert!(slack.runs().is_empty());
    slack.approve("answer").await;
    slack.all_done(2).await;
    assert_eq!(slack.started(), ["answer E1", "answer E2"]);

    // A file that is gone holds them too, until the owner turns the workflow off.
    std::fs::remove_file(slack.fx.space_dir.join("workflows/answer.yaml")).unwrap();
    slack.send(&event("E3", "C1:17", "U1")).await;
    wait_until(SOON, || slack.states().last().unwrap() == "accepted").await;
    let path = "/events/slack.mention/workflows/answer";
    slack.call("DELETE", path, None).await;
    slack.all_done(3).await;
    assert_eq!(slack.runs().len(), 2);
}

#[tokio::test]
async fn what_fails_shows_in_the_settings_and_holds_nothing() {
    let slack = Slack::new(5).await;
    slack.dispatch();
    slack.send_signed("not an event", 0).await;
    slack.all_done(1).await;
    let error = slack.status().await["last_error"].clone();
    let error = error.as_str().unwrap();
    assert!(error.contains("receive did not answer"), "{error}");

    // A run that fails before its turn in the chat.
    install_echo(&slack.fx, "echo 'the wire is cut' >&2; exit 1");
    connect_echo(&slack.fx, true).await;
    let look = "steps:
  - { id: look, type: action, with: { action: echo.say } }
  - { id: answer, type: agent_turn, depends_on: [look], with: { chat: origin } }
";
    slack.turn_on("answer", look).await;
    slack.send(&event("E1", "C1:17", "U1")).await;
    slack.all_done(2).await;
    let error = slack.status().await["last_error"].clone();
    let error = error.as_str().unwrap();
    let start = "answer failed at the step look: ";
    assert!(error.starts_with(start), "{error}");
    assert!(error.contains("the wire is cut"), "{error}");

    slack.turn_on("answer", ANSWER).await;
    slack.send(&event("E2", "C1:17", "U1")).await;
    slack.all_done(3).await;
    assert_eq!(slack.runs()[1].state, RunState::Done);
    assert_eq!(slack.status().await["last_error"], Value::Null);
}

#[tokio::test]
async fn a_second_workflow_of_an_event_leaves_the_error_of_the_first() {
    let slack = Slack::new(5).await;
    install_echo(&slack.fx, "echo 'the wire is cut' >&2; exit 1");
    connect_echo(&slack.fx, true).await;
    let look = "steps: [{ id: look, type: action, with: { action: echo.say } }]";
    slack.turn_on("answer", look).await;
    slack.turn_on("log", ANSWER).await;
    slack.dispatch();
    slack.send(&event("E1", "C1:17", "U1")).await;
    slack.all_done(1).await;
    let states: Vec<_> = slack.runs().iter().map(|run| run.state).collect();
    assert_eq!(states, [RunState::Failed, RunState::Done]);
    let error = slack.status().await["last_error"].clone();
    let error = error.as_str().unwrap();
    assert!(error.contains("the wire is cut"), "{error}");
}

#[tokio::test]
async fn a_run_that_cannot_be_saved_leaves_the_last_error_until_it_starts() {
    let slack = Slack::new(5).await;
    slack.dispatch();
    slack.send_signed("not an event", 0).await;
    slack.all_done(1).await;
    let error = slack.status().await["last_error"].clone();
    assert!(error.is_string());
    let trigger = "CREATE TRIGGER fault BEFORE INSERT ON workflow_runs
                   BEGIN SELECT RAISE(ABORT, 'the disk is full'); END";
    slack.db().execute_batch(trigger).unwrap();

    let waiting = || {
        let sql = "SELECT count(*) FROM received_events WHERE waiting_error LIKE '%disk is full%'";
        let count: usize = slack.db().query_row(sql, [], |row| row.get(0)).unwrap();
        count
    };
    for (count, id) in [(1, "E1"), (2, "E2")] {
        slack.send(&event(id, &format!("C1:{id}"), "U1")).await;
        wait_until(SOON, || waiting() == count).await;
        assert_eq!(slack.status().await["last_error"], error);
    }
    let stuck = async || {
        let uri = format!("/api/v1/spaces/{}/extensions", slack.fx.space_id);
        let (_, list) = slack.fx.http("GET", &uri, None).await;
        let extensions = list["extensions"].as_array().unwrap().clone();
        let of_slack = extensions.into_iter().find(|e| e["id"] == "slack");
        of_slack.unwrap()["events_stuck"].as_bool().unwrap()
    };
    assert!(stuck().await);

    slack.db().execute_batch("DROP TRIGGER fault").unwrap();
    slack.send(&event("E3", "C1:E3", "U1")).await;
    slack.all_done(4).await;
    assert_eq!(slack.status().await["last_error"], Value::Null);
    assert!(!stuck().await);
}

#[tokio::test]
async fn a_message_that_starts_nothing_leaves_the_last_error() {
    let slack = Slack::new(5).await;
    slack.dispatch();
    slack.send_signed("not an event", 0).await;
    slack.all_done(1).await;
    let error = slack.status().await["last_error"].clone();
    assert!(error.is_string());
    slack.send(&event("E1", "C1:1", "stranger")).await;
    slack.all_done(2).await;
    assert_eq!(slack.status().await["last_error"], error);
    slack.send(&event("E2", "C1:1", "U1")).await;
    slack.all_done(3).await;
    assert_eq!(slack.status().await["last_error"], Value::Null);
}

#[tokio::test]
async fn the_limit_per_hour_holds_for_events_that_waited_for_days() {
    let slack = Slack::new(5).await;
    slack.dispatch();
    slack.send(&event("E0", "C1:0", "U1")).await;
    slack.all_done(1).await;
    slack.write("answer", &format!("{ANSWER}\n"));
    for id in ["E1", "E2", "E3", "E4"] {
        slack.send(&event(id, "C1:1", "U1")).await;
    }
    let waiting = ["done", "accepted", "accepted", "accepted", "accepted"];
    wait_until(SOON, || slack.states() == waiting).await;
    let time = |time: chrono::DateTime<Utc>| time.to_rfc3339_opts(SecondsFormat::Millis, true);
    let (now, old) = (time(Utc::now()), time(Utc::now() - TimeDelta::days(3)));
    let db = slack.db();
    db.execute(
        "UPDATE received_events SET received_at = ?1 WHERE id > 1",
        [old],
    )
    .unwrap();
    // Two more may start now. Each end of a run is a time when old events are deleted.
    for n in 3..MAX_EVENT_RUNS_PER_HOUR {
        db.execute(
            "INSERT INTO event_runs VALUES (1, ?1, ?2)",
            (format!("w{n}"), &now),
        )
        .unwrap();
    }
    slack.approve("answer").await;
    wait_until(SOON, || slack.states().iter().all(|state| state == "done")).await;
    assert_eq!(slack.started(), ["answer E0", "answer E1", "answer E2"]);
    assert!(slack.status().await["paused_until"].is_string());
}

#[tokio::test]
async fn the_events_of_an_outside_extension_share_one_limit_per_hour() {
    let slack = Slack::new(5).await;
    let dm = "/events/slack.dm/workflows/answer";
    let read = slack
        .call("GET", &format!("{dm}?agent_id=polvo"), None)
        .await;
    let body = json!({ "agent_id": "polvo", "sha256": read["sha256"] });
    slack.call("PUT", dm, Some(body)).await;
    slack.dispatch();
    slack.send(&event("E0", "C1:0", "U1")).await;
    slack.all_done(1).await;
    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    for n in 1..MAX_EVENT_RUNS_PER_HOUR {
        let sql = "INSERT INTO event_runs SELECT MIN(id), ?1, ?2 FROM received_events";
        slack.db().execute(sql, (format!("w{n}"), &now)).unwrap();
    }
    let mut other = event("E1", "D1", "U1");
    other["event"] = json!("slack.dm");
    slack.send(&other).await;
    slack.all_done(2).await;
    assert_eq!(slack.started(), ["answer E0"]);
    assert_eq!(
        slack.status().await["last_error"],
        "60 runs started within an hour, so slack.dm did not start answer"
    );
}

#[tokio::test]
async fn over_the_limit_per_hour_events_are_dropped_and_the_settings_say_so() {
    let slack = Slack::new(5).await;
    let worker = slack.dispatch();
    slack.send(&event("E0", "C1:0", "U1")).await;
    slack.all_done(1).await;
    // As if the runs of this hour had started a while ago, one of them just before the others.
    let started = |minutes| {
        let at = Utc::now() - TimeDelta::minutes(minutes);
        at.to_rfc3339_opts(SecondsFormat::Millis, true)
    };
    let db = slack.db();
    for n in 1..MAX_EVENT_RUNS_PER_HOUR {
        let at = started(if n == 1 { 50 } else { 20 });
        let row = (format!("w{n}"), at);
        db.execute(
            "INSERT INTO event_runs SELECT id, ?1, ?2 FROM received_events",
            row,
        )
        .unwrap();
    }
    slack.send(&event("E1", "C1:1", "U1")).await;
    slack.all_done(2).await;
    assert_eq!(slack.started(), ["answer E0"]);
    let status = slack.status().await;
    let until = status["paused_until"].as_str().unwrap();
    let until = chrono::DateTime::parse_from_rfc3339(until).unwrap();
    let minutes = (until.to_utc() - Utc::now()).num_minutes();
    assert!((8..=10).contains(&minutes), "{minutes}");
    assert_eq!(
        status["last_error"],
        "60 runs started within an hour, so slack.mention did not start answer"
    );

    // The first of them is more than an hour old: there is room for one.
    db.execute(
        "UPDATE event_runs SET started_at = ?1 WHERE workflow = 'w1'",
        [started(61)],
    )
    .unwrap();
    slack.send(&event("E2", "C1:2", "U1")).await;
    slack.send(&event("E3", "C1:3", "U1")).await;
    slack.all_done(4).await;
    assert_eq!(slack.started(), ["answer E0", "answer E2"]);
    worker.abort();
}

#[tokio::test]
async fn a_restart_starts_what_was_saved_and_nothing_twice() {
    let slack = Slack::new(60_000).await;
    let worker = slack.dispatch();
    slack.send(&event("E1", "C1:17", "U1")).await;
    slack.send(&event("E2", "C1:17", "U1")).await;
    wait_until(SOON, || slack.states() == ["accepted"; 2]).await;
    wait_until(SOON, || slack.runs().len() == 1).await;
    // The server stops while E1's turn runs. E3 was saved, and `receive` has not read it.
    worker.abort();
    let _ = worker.await;
    slack.send(&event("E3", "C1:17", "U1")).await;
    assert_eq!(slack.states(), ["accepted", "accepted", "received"]);

    let (_turns, engine, worker) = slack.restarted().await;
    slack.all_done(3).await;
    let runs = runs_in(&engine);
    assert_eq!(named(&runs), ["answer E1", "answer E2", "answer E3"]);
    // The turn that was cut off is not run again by itself.
    let states: Vec<_> = runs.iter().map(|run| run.state).collect();
    assert_eq!(states, [RunState::Failed, RunState::Done, RunState::Done]);
    worker.abort();
}

#[tokio::test]
async fn a_restart_while_two_requests_are_read_loses_none_and_doubles_none() {
    let _places = BOTH_PLACES.lock().await;
    let slack = Slack::new(5).await;
    let github = slack.connect_github().await;
    let (of_slack, of_github) = (slack.hold_slow("slack"), slack.hold_slow("github"));
    let worker = slack.dispatch();
    slack.send(&event("E1-slow", "C1:17", "U1")).await;
    slack.send(&event("E2", "C1:17", "U1")).await;
    slack.send_to(&github, "slow", 0).await;
    of_slack.started().await;
    of_github.started().await;
    worker.abort();
    let _ = worker.await;
    assert_eq!(slack.states(), ["received"; 3]);

    of_slack.let_go();
    of_github.let_go();
    let (_turns, engine, worker) = slack.restarted().await;
    slack.all_done(3).await;
    assert_eq!(named(&runs_in(&engine)), ["answer E1-slow", "answer E2"]);
    worker.abort();
}

#[tokio::test]
async fn a_stop_between_a_start_and_its_note_does_not_start_the_run_twice() {
    let slack = Slack::new(5).await;
    slack.send(&event("E1", "C1:17", "U1")).await;
    let fx = &slack.fx;
    // The run started, and the server stopped before it wrote that down.
    let rules = (fx.storage).event_rules(&fx.space_id, &"slack".parse().unwrap());
    let subscription = rules.unwrap().unwrap().subscriptions.remove(0);
    let approved = approved_workflow(&fx.turns, &fx.space_id, &fx.space_dir, &subscription);
    let mut read = event("E1", "C1:17", "U1");
    read["restricted"] = json!(false);
    let read: ReceivedEvent = serde_json::from_value(read).unwrap();
    workflows::start_from_event(&fx.turns, approved.unwrap(), &read).unwrap();

    slack.dispatch();
    slack.all_done(1).await;
    assert_eq!(slack.started(), ["answer E1"]);
    assert_eq!(slack.runs()[0].state, RunState::Done);
}

#[tokio::test]
async fn a_done_event_is_forgotten_two_days_after_its_last_run_and_a_waiting_one_stays() {
    let slack = Slack::new(5).await;
    let worker = slack.dispatch();
    slack.send(&event("E1", "C1:17", "U1")).await;
    slack.all_done(1).await;
    slack.write("answer", "steps: []");
    slack.send(&event("E2", "C1:17", "U1")).await;
    wait_until(SOON, || slack.states() == ["done", "accepted"]).await;
    worker.abort();
    let _ = worker.await;

    let old = (Utc::now() - TimeDelta::days(3)).to_rfc3339();
    let db = slack.db();
    db.execute("UPDATE received_events SET received_at = ?1", [&old])
        .unwrap();
    db.execute("UPDATE event_runs SET started_at = ?1", [&old])
        .unwrap();
    slack.dispatch();
    wait_until(SOON, || slack.states() == ["accepted"]).await;
}
