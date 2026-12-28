//! The `run_action` tool, called as Claude Code and Antigravity call it: through the tools
//! bridge. Crab calls the same function without the bridge. The actions run in a stand-in for
//! the sandbox.

mod support;

use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use polvo::extensions::ActionCall;
use polvo::runtime::action_tool::{InTurn, TOOL_CALL_LIMIT, run_in_turn};
use polvo::runtime::crab::session::{TurnExecutionContext, drain_turn_events};
use polvo::runtime::steers::Steers;
use polvo::runtime::tools::tool_definitions;
use polvo::runtime::turn_output::TurnOutput;
use polvo::runtime::{FallbackRuntime, Runtime, RuntimeEvent, ToolsBridge, TurnRequest};
use polvo::types::{RunError, RunId, RunOutcome};
use sandcrab_agent::llm::fake::{ScriptedLlm, reply, text, tool_use};
use sandcrab_agent::{AgentBuilder, SessionOptions};
use serde_json::{Value, json};
use support::{ECHO_TOKEN, Fixture, connect_echo, install_echo, the_action_places, wait_until};
use tokio::sync::{mpsc, watch};

const SOON: Duration = Duration::from_secs(10);

/// The tools of one turn.
struct Turn {
    bridge: ToolsBridge,
    url: String,
    handle: String,
    /// True once the program of an action has started in the turn.
    ran_an_action: Arc<AtomicBool>,
}

/// A turn of `agent`, which goes on until its signal turns true or is dropped.
async fn turn_of(fx: &Fixture, agent: &str) -> (Turn, watch::Sender<bool>) {
    let bridge = ToolsBridge::start(&fx.services).await.unwrap();
    let turn = turn_request(fx, agent);
    let (stop, stopped) = watch::channel(false);
    let handle = bridge.mint(&turn, fx.space_dir.clone(), stopped).await;
    let url = format!("http://127.0.0.1:{}", bridge.port());
    let ran_an_action = turn.ran_an_action;
    let turn = Turn {
        bridge,
        url,
        handle,
        ran_an_action,
    };
    (turn, stop)
}

fn turn_request(fx: &Fixture, agent: &str) -> TurnRequest {
    TurnRequest {
        space_id: fx.space_id.clone(),
        agent_id: agent.into(),
        thread_id: fx.thread_id.clone(),
        run_id: "run".into(),
        ..Default::default()
    }
}

impl Turn {
    /// What the agent gets: whether it is an error, and the output.
    async fn run_action(&self, arguments: Value) -> (bool, Value) {
        let answer = self.call(arguments).send().await.unwrap();
        let answer: Value = answer.json().await.unwrap();
        (
            answer["is_error"].as_bool().unwrap(),
            answer["output"].clone(),
        )
    }

    fn call(&self, arguments: Value) -> reqwest::RequestBuilder {
        let body = json!({ "name": "run_action", "arguments": arguments });
        let sent = reqwest::Client::new().post(format!("{}/{}/call", self.url, self.handle));
        sent.json(&body)
    }

    async fn say(&self, input: Value) -> (bool, Value) {
        self.run_action(json!({ "action": "echo.say", "input": input }))
            .await
    }
}

#[tokio::test]
async fn without_a_name_it_lists_the_actions_that_the_space_can_run() {
    let fx = Fixture::new(0);
    fx.add_agent("ada", "Ada");
    install_echo(&fx, "cat");
    // Every agent of the space, not only the main one.
    let (turn, _stop) = turn_of(&fx, "ada").await;
    let none = json!({ "ok": true, "actions": [] });
    assert_eq!(turn.run_action(json!({})).await, (false, none.clone()));

    connect_echo(&fx, true).await;
    let listed =
        json!({ "ok": true, "actions": [{ "name": "echo.say", "description": "Says it" }] });
    assert_eq!(turn.run_action(json!({})).await, (false, listed));

    connect_echo(&fx, false).await;
    assert_eq!(turn.run_action(json!({})).await, (false, none));
}

#[tokio::test]
async fn a_call_gets_the_input_and_the_connection_and_answers_with_the_masked_json() {
    let fx = Fixture::new(0);
    fx.add_agent("ada", "Ada");
    install_echo(&fx, "cat");
    connect_echo(&fx, true).await;
    let (turn, _stop) = turn_of(&fx, "ada").await;

    let (is_error, output) = turn.say(json!({ "text": "Hello" })).await;
    assert!(!is_error, "{output}");
    let expected = json!({
        "ok": true,
        "answer": {
            "input": { "text": "Hello" },
            "event": null,
            "results": {},
            "settings": { "channel": "C1" },
            "credentials": { "token": "***" },
        },
    });
    assert_eq!(output, expected);
    // Its program started, so the turn is not tried again by itself.
    assert!(turn.ran_an_action.load(Ordering::Relaxed));
}

#[tokio::test]
async fn a_call_is_refused_as_a_step_is_and_nothing_runs() {
    let fx = Fixture::new(0);
    let dir = fx.services.data_dir.clone();
    install_echo(&fx, &format!("touch {}/ran", dir.display()));
    let (turn, _stop) = turn_of(&fx, "polvo").await;
    let refused = async |arguments: Value| {
        let (is_error, output) = turn.run_action(arguments).await;
        assert!(is_error, "{output}");
        assert_eq!(output["error"], "action_failed");
        output["message"].as_str().unwrap().to_string()
    };
    let say = json!({ "action": "echo.say" });

    assert_eq!(
        refused(say.clone()).await,
        "the extension echo is not connected in this space. The owner connects it in the settings"
    );
    connect_echo(&fx, true).await;
    assert_eq!(
        refused(json!({ "action": "echo.shout" })).await,
        "extension echo has no action echo.shout"
    );
    // A name that is no text is an error, not the list.
    assert_eq!(
        refused(json!({ "action": ["echo.say"] })).await,
        "`action` is the name of one action, as text: `extension.action`"
    );
    // The limit of the input of a step, which is that of a workflow file.
    let large = json!({ "action": "echo.say", "input": { "text": "x".repeat(64 * 1024) } });
    assert_eq!(
        refused(large).await,
        "the input of echo.say is larger than 64 KiB"
    );
    let unnamed = refused(json!({ "action": "say" })).await;
    assert!(
        unnamed.contains("write it as `extension.action`"),
        "{unnamed}"
    );

    // A newer manifest asks for one more credential: until the owner gives it, no action runs,
    // and none is listed.
    let manifest = json!({
        "api": 0,
        "title": "Echo",
        "credentials": [
            { "key": "token", "label": "Token" },
            { "key": "signing_secret", "label": "Signing secret" },
        ],
        "actions": { "say": { "description": "Says it", "run": ["sh", "say.sh"] } },
    });
    let file = dir.join("extensions/echo/extension.yaml");
    std::fs::write(file, manifest.to_string()).unwrap();
    assert_eq!(
        refused(say).await,
        "Signing secret is needed for the extension echo. The owner gives it in the settings"
    );
    let listed = turn.run_action(json!({})).await;
    assert_eq!(listed, (false, json!({ "ok": true, "actions": [] })));
    assert!(!dir.join("ran").exists());
}

#[tokio::test]
async fn a_skip_is_no_error_and_says_why() {
    let fx = Fixture::new(0);
    // The reason is masked too.
    install_echo(
        &fx,
        &format!(r#"echo '{{"skip": "no thread for {ECHO_TOKEN}"}}'"#),
    );
    connect_echo(&fx, true).await;
    let (turn, _stop) = turn_of(&fx, "polvo").await;
    let skipped = json!({ "ok": true, "skipped": "no thread for ***" });
    assert_eq!(turn.say(Value::Null).await, (false, skipped));
}

#[tokio::test]
async fn an_error_reaches_the_agent_without_the_secret() {
    let fx = Fixture::new(0);
    install_echo(&fx, &format!("echo 'bad token {ECHO_TOKEN}' >&2; exit 1"));
    connect_echo(&fx, true).await;
    let (turn, _stop) = turn_of(&fx, "polvo").await;
    let (is_error, output) = turn.say(Value::Null).await;
    assert!(is_error, "{output}");
    assert_eq!(output["message"], "echo.say failed: bad token ***");
    assert!(!output.to_string().contains(ECHO_TOKEN));
}

/// A cancelled turn stops its action: the call answers when the program and its sandbox are
/// gone. A turn that is over stops it the same way.
#[tokio::test]
async fn a_cancelled_turn_stops_its_action_and_its_sandbox() {
    let fx = Fixture::new(0);
    let dir = fx.services.data_dir.clone();
    let read = |file: &str| std::fs::read_to_string(dir.join(file)).unwrap_or_default();
    // Each run counts itself once, then leaves a mark for as long as it lives.
    let script = "printf x >> {dir}/ran; while printf x >> {dir}/alive; do sleep 0.02; done";
    install_echo(&fx, &script.replace("{dir}", &dir.display().to_string()));
    connect_echo(&fx, true).await;

    for cancel in [true, false] {
        std::fs::remove_file(dir.join("alive")).ok();
        let (turn, stop) = turn_of(&fx, "polvo").await;
        let end = async {
            wait_until(SOON, || read("alive").len() > 2).await;
            if cancel {
                stop.send(true).unwrap();
            } else {
                // The run ended, and its signal is gone.
                drop(stop);
            }
        };
        let ((is_error, output), ()) = tokio::join!(turn.say(Value::Null), end);
        assert!(is_error, "{output}");
        assert_eq!(
            output["message"],
            "echo.say was stopped. It may already have had its effect"
        );
        // The call has answered, so the action is gone: it leaves no mark any more.
        let marks = read("alive").len();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(read("alive").len(), marks);
    }
    assert_eq!(read("ran").len(), 2);
}

/// At most two actions run at once. A call that does not get its turn in time has started
/// nothing, and says so: the agent can call again.
#[tokio::test]
async fn a_call_that_waits_too_long_for_its_turn_runs_nothing_and_says_so() {
    let _places = the_action_places().await;
    let fx = Fixture::new(0);
    let dir = fx.services.data_dir.clone();
    let ran = || std::fs::read_to_string(dir.join("ran")).unwrap_or_default();
    let script = format!("printf x >> {}/ran; sleep 2; echo 1", dir.display());
    install_echo(&fx, &script);
    connect_echo(&fx, true).await;
    let (turn, _stop) = turn_of(&fx, "polvo").await;

    let ran_late = AtomicBool::new(false);
    let late = async {
        wait_until(SOON, || ran().len() == 2).await;
        let call = ActionCall {
            credentials: [("token".to_string(), ECHO_TOKEN.to_string())].into(),
            ..ActionCall::default()
        };
        let (_stop, stopped) = watch::channel(false);
        let name = "echo.say".parse().unwrap();
        let turn = InTurn {
            stopped: &stopped,
            ran_an_action: &ran_late,
            start_limit: Duration::from_millis(200),
        };
        run_in_turn(&dir, false, &name, &call, turn).await
    };
    let (first, second, late) = tokio::join!(turn.say(Value::Null), turn.say(Value::Null), late);
    let done = (false, json!({ "ok": true, "answer": 1 }));
    assert_eq!((first, second), (done.clone(), done));
    let late = late.unwrap_err().to_string();
    assert!(
        late.starts_with("echo.say did not start: it waited 0 seconds for its turn"),
        "{late}"
    );
    assert!(
        late.ends_with("Nothing was run, so you can call it again"),
        "{late}"
    );
    assert_eq!(ran().len(), 2);
    // Nothing was run, so the turn may still be tried again.
    assert!(!ran_late.load(Ordering::Relaxed));
}

/// The harness gave up on the call and closed the connection: the action is stopped, and does
/// not go on behind an agent that may call it again.
#[tokio::test]
async fn a_call_that_nobody_waits_for_any_more_stops_its_action() {
    let fx = Fixture::new(0);
    let (read, _) = install_lasting(&fx);
    connect_echo(&fx, true).await;
    let (turn, _stop) = turn_of(&fx, "polvo").await;

    // Given up as soon as the action runs: the request is dropped, which closes its connection.
    tokio::select! {
        answer = turn.call(json!({ "action": "echo.say" })).send() => panic!("{answer:?}"),
        () = wait_until(SOON, || read("alive").len() > 2) => {}
    }
    // It stops soon after, and then leaves no mark any more.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let marks = read("alive").len();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(read("alive").len(), marks);
    assert_eq!(read("ran").len(), 1);
}

/// The end of a run takes its tools away, and is over only when its action is gone: what
/// starts after the run never works beside a sandbox of it.
#[tokio::test]
async fn the_end_of_a_run_waits_until_its_action_is_gone() {
    let fx = Fixture::new(0);
    let dir = fx.services.data_dir.clone();
    let alive = dir.join("alive");
    // It leaves marks without a pause, so that it leaves some in any moment that it lives.
    let script = format!("while printf x >> {}; do :; done", alive.display());
    install_echo(&fx, &script);
    let read = |_: &str| std::fs::metadata(&alive).map_or(0, |file| file.len());
    connect_echo(&fx, true).await;
    let (turn, stop) = turn_of(&fx, "polvo").await;

    // The agent's side does not wait for the answer.
    let call = turn.call(json!({ "action": "echo.say" })).send();
    let end = async {
        wait_until(SOON, || read("alive") > 2).await;
        // As a run ends: its signal closes, then the bridge is asked.
        drop(stop);
        turn.bridge.revoke_run(&"run".into()).await;
        read("alive")
    };
    let (_, marks) = tokio::join!(call, end);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(read("alive"), marks);
    // The tools are gone with the run.
    let late = turn.call(json!({})).send().await.unwrap();
    assert_eq!(late.status(), reqwest::StatusCode::UNAUTHORIZED);
}

/// An action that counts itself once in `ran`, then leaves a mark in `alive` for as long as it
/// lives. Returns how to read such a file, and the script.
fn install_lasting(fx: &Fixture) -> (impl Fn(&str) -> String + use<>, String) {
    let dir = fx.services.data_dir.clone();
    let script = "printf x >> {dir}/ran; while printf x >> {dir}/alive; do sleep 0.02; done";
    let script = script.replace("{dir}", &dir.display().to_string());
    install_echo(fx, &script);
    let read = move |file: &str| std::fs::read_to_string(dir.join(file)).unwrap_or_default();
    (read, script)
}

/// An action that ends only when two of it have started: calls that ran one after the other
/// would never end.
fn install_pair(fx: &Fixture) {
    let ran = fx.services.data_dir.join("ran");
    let script =
        "printf x >> {ran}; while [ \"$(wc -c < {ran})\" -lt 2 ]; do sleep 0.02; done; cat";
    install_echo(fx, &script.replace("{ran}", &ran.display().to_string()));
}

/// Crab calls the tool without the bridge: Sandcrab asks for the call, and the turn answers.
/// Two calls of one round run side by side, and the model gets the masked answers.
#[tokio::test]
async fn crab_runs_the_calls_of_one_round_side_by_side_and_answers_the_model() {
    let _places = the_action_places().await;
    let fx = Fixture::new(0);
    install_pair(&fx);
    connect_echo(&fx, true).await;
    let say = |id: &str| {
        let arguments = json!({ "action": "echo.say", "input": { "text": id } });
        tool_use(id, "run_action", arguments)
    };
    let llm = Arc::new(ScriptedLlm::new(vec![
        reply(vec![say("c1"), say("c2")], "tool_use"),
        reply(vec![text("Done")], "end_turn"),
    ]));
    let (_stop, stopped) = watch::channel(false);
    let (result, events) = crab_turn(&fx, llm.clone(), stopped).await;

    assert_eq!(result, RunOutcome::Succeeded);
    let answers: Vec<&RuntimeEvent> = events
        .iter()
        .filter(|event| matches!(event, RuntimeEvent::ToolFinished { .. }))
        .collect();
    assert_eq!(answers.len(), 2, "{events:?}");
    for answer in answers {
        let RuntimeEvent::ToolFinished {
            is_error, output, ..
        } = answer
        else {
            unreachable!()
        };
        assert!(!is_error, "{output}");
        assert!(
            output.contains("C1") && !output.contains(ECHO_TOKEN),
            "{output}"
        );
    }
    // What the model read in its second request.
    let read = json!(llm.requests()[1]).to_string();
    assert!(read.contains("c1") && read.contains("c2"), "{read}");
    assert!(read.contains("C1") && !read.contains(ECHO_TOKEN), "{read}");
}

/// A cancelled Crab turn is over only when its action and the sandbox of it are gone.
#[tokio::test]
async fn a_cancelled_crab_turn_ends_when_its_action_is_gone() {
    let fx = Fixture::new(0);
    let (read, _) = install_lasting(&fx);
    connect_echo(&fx, true).await;
    let arguments = json!({ "action": "echo.say" });
    let llm = Arc::new(ScriptedLlm::new(vec![reply(
        vec![tool_use("c1", "run_action", arguments)],
        "tool_use",
    )]));
    let (stop, stopped) = watch::channel(false);
    let cancel = async {
        wait_until(SOON, || read("alive").len() > 2).await;
        stop.send(true).unwrap();
    };
    let ((result, events), ()) = tokio::join!(crab_turn(&fx, llm, stopped), cancel);

    let marks = read("alive").len();
    assert_eq!(result, RunOutcome::Cancelled);
    // The chat gets the end that the action had, and not also Sandcrab's, which gave up on the
    // call before.
    let ends = events.iter().filter_map(|event| match event {
        RuntimeEvent::ToolFinished { output, .. } => Some(output.to_string()),
        _ => None,
    });
    let ends: Vec<_> = ends.collect();
    assert_eq!(ends.len(), 1, "{ends:?}");
    assert!(ends[0].contains("echo.say was stopped"), "{ends:?}");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(read("alive").len(), marks);
}

/// One turn of Crab with `llm` as its model and no sandbox of its own, as `CrabRuntime` runs
/// it: a cancel of the run also cancels the session. Returns how it ended and what it sent.
async fn crab_turn(
    fx: &Fixture,
    llm: Arc<ScriptedLlm>,
    mut cancel: watch::Receiver<bool>,
) -> (RunOutcome, Vec<RuntimeEvent>) {
    let mut builder = AgentBuilder::new(llm).without_tools();
    for tool in tool_definitions(&fx.storage, &turn_request(fx, "polvo"), true) {
        builder = builder.caller_tool(tool);
    }
    let agent = builder.build().unwrap();
    let (handle, mut events) = agent.start(SessionOptions::new()).await.unwrap();
    let ctx = TurnExecutionContext {
        turn: turn_request(fx, "polvo"),
        cancel: cancel.clone(),
        provider: "test".into(),
        account_alias: "test".into(),
        served_model: "test".into(),
        space_root: Some(fx.space_dir.clone()),
        services: Some(fx.services.clone()),
    };
    let (sink, mut sent) = mpsc::channel(256);
    handle.prompt("Say it.").unwrap();
    let output = TurnOutput::new(&ctx.turn, "test", "test", &sink);
    let steers = Steers::default().open(&ctx.turn.run_id);
    let stop = async {
        let _ = cancel.wait_for(|cancelled| *cancelled).await;
        let _ = handle.cancel();
        std::future::pending().await
    };
    let result = tokio::select! {
        result = drain_turn_events(&ctx, &handle, &mut events, steers, output) => result,
        result = stop => result,
    };
    drop(sink);
    let mut events = Vec::new();
    while let Some(event) = sent.recv().await {
        events.push(event);
    }
    (result.outcome, events)
}

/// Fails each attempt, after an action ran in the first if `acts`.
struct Fails {
    acts: bool,
    attempts: AtomicUsize,
}

#[async_trait::async_trait]
impl Runtime for Fails {
    async fn run_turn(&self, req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>) {
        self.attempts.fetch_add(1, Ordering::Relaxed);
        req.ran_an_action.store(self.acts, Ordering::Relaxed);
        let error = RunError {
            code: "model_failed".into(),
            message: "The model failed".into(),
        };
        let (outcome, error) = (RunOutcome::Failed, Some(error));
        let _ = sink
            .send(RuntimeEvent::RunFinished { outcome, error })
            .await;
    }

    async fn cancel(&self, _run_id: &RunId) {}
}

/// An action is never repeated by itself, and a new attempt of a turn could call it again. So
/// a turn in which an action ran ends with its error: no other attempt, and no other model.
#[tokio::test(start_paused = true)]
async fn a_turn_in_which_an_action_ran_is_not_tried_again() {
    let fx = Fixture::new(0);
    let uri = format!("/api/v1/spaces/{}/agents/polvo", fx.space_id);
    let fallbacks = json!({
        "model": "first-model",
        "use_default_model": false,
        "fallbacks": [{ "harness": "crab", "model": "second-model" }],
    });
    let (status, answer) = fx.http("PATCH", &uri, Some(fallbacks)).await;
    assert!(status.is_success(), "{answer}");

    for (acts, attempts) in [(true, 1), (false, 6)] {
        let inner = Arc::new(Fails {
            acts,
            attempts: AtomicUsize::new(0),
        });
        let (sink, mut events) = mpsc::channel(64);
        FallbackRuntime::new(inner.clone(), fx.storage.clone())
            .run_turn(turn_request(&fx, "polvo"), sink)
            .await;
        assert_eq!(inner.attempts.load(Ordering::Relaxed), attempts);
        let mut ends = Vec::new();
        while let Some(event) = events.recv().await {
            if let RuntimeEvent::RunFinished { outcome, error } = event {
                ends.push((outcome, error.unwrap().message));
            }
        }
        assert_eq!(ends.len(), 1, "{ends:?}");
        assert_eq!(ends[0].0, RunOutcome::Failed);
    }
}

/// The proxy runs the calls of one turn side by side, and gives up on one before the harness
/// that waits the shortest for a tool does.
#[tokio::test]
async fn the_mcp_proxy_runs_calls_side_by_side_and_gives_up_before_a_harness_does() {
    let proxy = include_str!("../src/runtime/acp/polvo_mcp.py");
    let limit = format!("\nTIMEOUT_SECONDS = {}\n", TOOL_CALL_LIMIT.as_secs());
    assert!(proxy.contains(&limit));
    // Antigravity waits 180 seconds. The longest tool waits a minute to start, runs a minute
    // and has 30 seconds to stop its sandbox.
    assert!((151..180).contains(&TOOL_CALL_LIMIT.as_secs()));

    let _places = the_action_places().await;
    let fx = Fixture::new(0);
    install_pair(&fx);
    connect_echo(&fx, true).await;
    let (turn, _stop) = turn_of(&fx, "polvo").await;
    let call = |id: u32| {
        json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": { "name": "run_action", "arguments": { "action": "echo.say" } } })
    };
    let answers = asked_of_the_proxy(&turn, vec![call(1), call(2)]).await;
    assert_eq!(answers.len(), 2);
    for answer in answers {
        assert_eq!(answer["result"]["isError"], false, "{answer}");
    }
}

/// What the proxy answers to `asked`, in the order of its answers.
async fn asked_of_the_proxy(turn: &Turn, asked: Vec<Value>) -> Vec<Value> {
    let mut proxy = Command::new("/usr/bin/python3");
    proxy.arg("-I").arg(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/runtime/acp/polvo_mcp.py"
    ));
    proxy.env("POLVO_TOOLS_URL", &turn.url);
    proxy.env("POLVO_TOOLS_HANDLE", &turn.handle);
    proxy.stdin(Stdio::piped()).stdout(Stdio::piped());
    // The bridge answers on this thread, so the proxy is waited for on another.
    let answers = tokio::task::spawn_blocking(move || {
        let mut proxy = proxy.spawn().unwrap();
        let mut stdin = proxy.stdin.take().unwrap();
        for message in asked {
            writeln!(stdin, "{message}").unwrap();
        }
        drop(stdin);
        let printed = proxy.wait_with_output().unwrap().stdout;
        let lines = String::from_utf8(printed).unwrap();
        let answers = lines
            .lines()
            .map(|line| serde_json::from_str(line).unwrap());
        answers.collect::<Vec<Value>>()
    });
    answers.await.unwrap()
}

/// Claude Code and Antigravity reach the bridge through this program, as an MCP server.
#[tokio::test]
async fn the_mcp_proxy_lists_the_tool_and_passes_a_call_on() {
    let fx = Fixture::new(0);
    install_echo(&fx, "cat");
    connect_echo(&fx, true).await;
    let (turn, _stop) = turn_of(&fx, "polvo").await;

    let arguments = json!({ "action": "echo.say", "input": "Hello" });
    let asked = vec![
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": { "name": "run_action", "arguments": arguments } }),
    ];
    let answers = asked_of_the_proxy(&turn, asked).await;

    let tools = answers[0]["result"]["tools"].as_array().unwrap();
    let tool = tools.iter().find(|tool| tool["name"] == "run_action");
    let tool = tool.expect("run_action is listed");
    assert_eq!(
        tool["inputSchema"]["properties"]["action"]["type"],
        "string"
    );
    let result = &answers[1]["result"];
    assert_eq!(result["isError"], false, "{result}");
    let output: Value =
        serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(output["answer"]["input"], "Hello");
    assert_eq!(output["answer"]["settings"], json!({ "channel": "C1" }));
}
