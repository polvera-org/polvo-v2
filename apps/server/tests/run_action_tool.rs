//! The `run_action` tool, called as Claude Code and Antigravity call it: through the tools
//! bridge. Crab calls the same function without the bridge. The actions run in a stand-in for
//! the sandbox.

mod support;

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Duration;

use polvo::extensions::ActionCall;
use polvo::runtime::action_tool::run_in_turn;
use polvo::runtime::{ToolsBridge, TurnRequest};
use serde_json::{Value, json};
use support::{ECHO_TOKEN, Fixture, connect_echo, install_echo, the_action_places, wait_until};
use tokio::sync::watch;

const SOON: Duration = Duration::from_secs(10);

/// The tools of one turn.
struct Turn {
    url: String,
    handle: String,
}

/// A turn of `agent`, which goes on until its signal turns true or is dropped.
async fn turn_of(fx: &Fixture, agent: &str) -> (Turn, watch::Sender<bool>) {
    let bridge = ToolsBridge::start(&fx.services).await.unwrap();
    let turn = TurnRequest {
        space_id: fx.space_id.clone(),
        agent_id: agent.into(),
        thread_id: fx.thread_id.clone(),
        run_id: "run".into(),
        ..Default::default()
    };
    let (stop, stopped) = watch::channel(false);
    let handle = bridge.mint(&turn, fx.space_dir.clone(), stopped).await;
    let url = format!("http://127.0.0.1:{}", bridge.port());
    (Turn { url, handle }, stop)
}

impl Turn {
    /// What the agent gets: whether it is an error, and the output.
    async fn run_action(&self, arguments: Value) -> (bool, Value) {
        let body = json!({ "name": "run_action", "arguments": arguments });
        let sent = reqwest::Client::new().post(format!("{}/{}/call", self.url, self.handle));
        let answer: Value = sent.json(&body).send().await.unwrap().json().await.unwrap();
        (
            answer["is_error"].as_bool().unwrap(),
            answer["output"].clone(),
        )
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

    let late = async {
        wait_until(SOON, || ran().len() == 2).await;
        let call = ActionCall {
            credentials: [("token".to_string(), ECHO_TOKEN.to_string())].into(),
            ..ActionCall::default()
        };
        let (_stop, stopped) = watch::channel(false);
        let name = "echo.say".parse().unwrap();
        let limit = Duration::from_millis(200);
        run_in_turn(&dir, false, &name, &call, &stopped, limit).await
    };
    let (first, second, late) = tokio::join!(turn.say(Value::Null), turn.say(Value::Null), late);
    let done = (false, json!({ "ok": true, "answer": 1 }));
    assert_eq!((first, second), (done.clone(), done));
    let late = late.unwrap_err().to_string();
    assert!(
        late.starts_with("echo.say did not start: other actions ran"),
        "{late}"
    );
    assert!(
        late.ends_with("Nothing was run, so you can call it again"),
        "{late}"
    );
    assert_eq!(ran().len(), 2);
}

/// Claude Code and Antigravity reach the bridge through this program, as an MCP server.
#[tokio::test]
async fn the_mcp_proxy_lists_the_tool_and_passes_a_call_on() {
    let fx = Fixture::new(0);
    install_echo(&fx, "cat");
    connect_echo(&fx, true).await;
    let (turn, _stop) = turn_of(&fx, "polvo").await;

    let mut proxy = Command::new("python3");
    proxy.arg(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/runtime/acp/polvo_mcp.py"
    ));
    proxy.env("POLVO_TOOLS_URL", &turn.url);
    proxy.env("POLVO_TOOLS_HANDLE", &turn.handle);
    proxy.stdin(Stdio::piped()).stdout(Stdio::piped());
    let arguments = json!({ "action": "echo.say", "input": "Hello" });
    let asked = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": { "name": "run_action", "arguments": arguments } }),
    ];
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
    let answers = answers.await.unwrap();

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
