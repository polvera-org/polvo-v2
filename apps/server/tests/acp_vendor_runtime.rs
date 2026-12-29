use polvo::runtime::acp::{AcpTurn, guest_argv, run_host_turn, vendor_model};
use polvo::runtime::steers::Steers;
use polvo::runtime::turn_output::TurnOutput;
use polvo::runtime::{RuntimeEvent, Steered, TurnRequest};
use polvo::spaces::schema::normalize_harness;
use sandcrab_agent::engine::TurnOutcome;
use serde_json::json;
use tokio::sync::{Notify, mpsc, watch};

#[test]
fn guest_argv_uses_pinned_payload_paths() {
    let claude = guest_argv("claude").unwrap();
    assert_eq!(claude[0], "/usr/local/bin/node");
    assert!(claude[1].contains("claude-agent-acp"));
    let agy = guest_argv("antigravity").unwrap();
    assert_eq!(agy[0], "/opt/polvo/bin/agy");
    assert!(agy.contains(&"--gemini-dir".to_string()));
}

#[test]
fn vendor_models_fall_back_when_the_agent_still_has_a_crab_model() {
    assert_eq!(
        vendor_model("claude", "subq-savant-latest"),
        "claude-sonnet-5-6"
    );
    for model in ["claude-opus-5-6", "claude-opus-5-5", "claude-sonnet-5-5"] {
        assert_eq!(vendor_model("claude", model), model);
    }
    assert_eq!(vendor_model("antigravity", "GPT-5.4"), "gemini-4-neon");
    assert_eq!(
        vendor_model("antigravity", "gemini-4-carbon"),
        "gemini-4-carbon"
    );
    // Antigravity had this model once and now refuses its name.
    assert_eq!(
        vendor_model("antigravity", "gemini-3.8-flash"),
        "gemini-4-neon"
    );
}

#[test]
fn harness_aliases_normalize() {
    assert_eq!(normalize_harness("Claude-Code"), "claude");
    assert_eq!(normalize_harness("agy"), "antigravity");
    assert_eq!(normalize_harness("crab"), "crab");
    assert_eq!(normalize_harness(""), "crab");
}

/// Runs a turn and returns how it ended and one line for each event.
async fn run(
    argv: &[&str],
    text: &str,
    resume_session: Option<&str>,
    cancel: &mut watch::Receiver<bool>,
) -> (Result<TurnOutcome, String>, Vec<String>) {
    let argv: Vec<String> = argv.iter().map(ToString::to_string).collect();
    let req = TurnRequest {
        run_id: "run".into(),
        ..TurnRequest::default()
    };
    let turn = AcpTurn {
        cwd: ".",
        system_prompt: "system",
        context: "<context>now</context>",
        text: &|session| match session {
            Some(_) => text.to_string(),
            None => format!("history, {text}"),
        },
        resume_session,
        must_resume: false,
        model: "asked-model",
        mcp_servers: &json!([]),
        run_id: &req.run_id,
        steers: &Default::default(),
        token: None,
    };
    let (sink, mut events) = mpsc::channel(256);
    let mut output = TurnOutput::new(&req, "claude", "work", &sink);
    let outcome = run_host_turn(&argv, &turn, cancel, &mut output).await;
    drop(sink);
    let mut lines = Vec::new();
    while let Some(event) = events.recv().await {
        lines.push(match event {
            RuntimeEvent::MessageCreated { .. } => "message".to_string(),
            RuntimeEvent::MessageDelta { text, .. } => format!("+ {text}"),
            RuntimeEvent::MessageCompleted { text, .. } => format!("= {text}"),
            RuntimeEvent::ToolStarted {
                tool_call_id,
                name,
                input,
            } => format!("{tool_call_id} {name}: {input}"),
            RuntimeEvent::ToolFinished {
                tool_call_id,
                is_error,
                output,
                images,
            } => format!(
                "{tool_call_id} error={is_error}: {output}{}",
                images.concat()
            ),
            RuntimeEvent::UsageRecorded(usage) => format!(
                "{} {} {} in={} out={} read={} write={}",
                usage.provider,
                usage.account_alias,
                usage.served_model,
                usage.input_tokens,
                usage.output_tokens,
                usage.cache_read_tokens,
                usage.cache_write_tokens,
            ),
            RuntimeEvent::RunUsage {
                input_tokens,
                output_tokens,
            } => format!("total in={input_tokens} out={output_tokens}"),
            RuntimeEvent::NativeSessionUpdated { native_session_id } => native_session_id,
            other => format!("{other:?}"),
        });
    }
    (outcome.map_err(|err| format!("{err:#}")), lines)
}

const FAKE: &[&str] = &[
    "python3",
    concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fake_acp.py"),
];

const USAGE: [&str; 2] = [
    "claude work asked-model in=28 out=7 read=20 write=3",
    "total in=28 out=7",
];

/// What the fake agent streams about its two replies before it ends.
const REPLIES: [&str; 4] = [
    "claude work big in=28 out=7 read=20 write=3",
    "total in=28 out=7",
    "claude work small in=2 out=1 read=0 write=0",
    "total in=30 out=8",
];

#[tokio::test]
async fn a_turn_reports_text_tools_and_usage_and_is_never_stuck_on_a_question() {
    let (_cancel, mut never) = watch::channel(false);
    let (outcome, events) = run(FAKE, "use tools", Some("sess_old"), &mut never).await;
    assert_eq!(outcome, Ok(TurnOutcome::Done));
    assert_eq!(
        events,
        [
            "message",
            "+ Let me ",
            "+ look.",
            "= Let me look.",
            r#"t1 Bash: {"description":"Terminal"}"#,
            r#"t1 Bash: {"command":"ls","description":"List"}"#,
            "t1 error=false: README.md",
            r#"t2 edit: {"description":"Edit notes"}"#,
            "t2 error=true: File not found",
            r#"t3 read: {"file_path":"/tmp/a.png"}"#,
            "t3 error=false: Looked at itaW1hZ2U=",
            "message",
            "+ Done.",
            "= Done.",
            "message",
            "+ One more thing.",
            "= One more thing.",
            "sess_old",
            "claude work big in=115 out=20 read=100 write=5",
            "total in=115 out=20",
            "claude work small in=1 out=2 read=0 write=0",
            "total in=116 out=22",
        ]
    );
}

#[tokio::test]
async fn only_an_agent_that_lost_its_session_gets_the_history() {
    let (_cancel, mut never) = watch::channel(false);
    for (resume, reply, session) in [
        (Some("sess_old"), "ACP: hi", "sess_old"),
        (Some("sess_lost"), "ACP: history, hi", "sess_fake"),
        (None, "ACP: history, hi", "sess_fake"),
    ] {
        let (outcome, events) = run(FAKE, "hi", resume, &mut never).await;
        assert_eq!(outcome, Ok(TurnOutcome::Done));
        let (delta, whole) = (format!("+ {reply}"), format!("= {reply}"));
        let expected = ["message", &delta, &whole, session, USAGE[0], USAGE[1]];
        assert_eq!(events, expected);
    }
}

#[tokio::test]
async fn a_failed_turn_says_why_and_keeps_its_text_and_usage() {
    let (_cancel, mut never) = watch::channel(false);
    let session = Some("sess_old");
    let (outcome, events) = run(FAKE, "refuse", session, &mut never).await;
    assert_eq!(outcome, Ok(TurnOutcome::Refused));
    assert_eq!(events, ["sess_old", USAGE[0], USAGE[1]]);

    let (outcome, events) = run(FAKE, "fail", session, &mut never).await;
    assert_eq!(outcome.unwrap_err(), r#"You hit your limit "rate_limit""#);
    assert_eq!(events, REPLIES);

    let (outcome, events) = run(FAKE, "crash", session, &mut never).await;
    let error = outcome.unwrap_err();
    assert!(error.ends_with("boom: no space left"), "{error}");
    assert_eq!(events[..3], ["message", "+ Half an ans", "= Half an ans"]);
    assert_eq!(events[3..], REPLIES);
}

#[tokio::test]
async fn a_cancel_ends_the_turn_while_the_agent_starts() {
    let (cancel, mut cancelled) = watch::channel(false);
    let cancel_soon = async {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        cancel.send_replace(true);
    };
    let silent = run(&["sleep", "60"], "hi", None, &mut cancelled);
    let ((outcome, events), ()) = tokio::join!(silent, cancel_soon);
    assert_eq!(outcome, Ok(TurnOutcome::Interrupted));
    assert!(events.is_empty(), "{events:?}");
}

/// Runs a turn that gets a message after its first tool call. Returns what became of the message
/// and how the turn ended.
async fn steer(how: &str, stop: Option<Stop>) -> (Steered, Result<TurnOutcome, String>) {
    let argv: Vec<String> = FAKE.iter().map(ToString::to_string).collect();
    let req = TurnRequest {
        run_id: "run".into(),
        ..TurnRequest::default()
    };
    let steers = Steers::default();
    let turn = AcpTurn {
        cwd: ".",
        system_prompt: "system",
        context: "<context>now</context>",
        text: &|_| format!("steered: {how}"),
        resume_session: None,
        must_resume: false,
        model: "asked-model",
        mcp_servers: &json!([]),
        run_id: &req.run_id,
        steers: &steers,
        token: None,
    };
    let (sink, mut events) = mpsc::channel(256);
    let (cancel, mut cancelled) = watch::channel(false);
    let run = async {
        let mut output = TurnOutput::new(&req, "claude", "work", &sink);
        let outcome = run_host_turn(&argv, &turn, &mut cancelled, &mut output).await;
        drop(output);
        outcome.map_err(|err| format!("{err:#}"))
    };
    let first_tool = Notify::new();
    let watch = async {
        let mut ended = 0;
        while let Some(event) = events.recv().await {
            if matches!(event, RuntimeEvent::ToolFinished { .. }) {
                ended += 1;
                if ended == 1 {
                    first_tool.notify_one();
                } else if stop == Some(Stop::AfterTheOffer) {
                    cancel.send_replace(true);
                }
            }
        }
    };
    let offer = async {
        first_tool.notified().await;
        if stop == Some(Stop::BeforeTheOffer) {
            cancel.send_replace(true);
        }
        let text = " and\r\nthis:\n\n[a b.png](/workspace/attachments/a b.png) \n";
        steers.steer(&req.run_id, text).await
    };
    let turn = async { tokio::join!(run, offer) };
    let (outcome, steered) = tokio::select! {
        ended = turn => ended,
        () = async { watch.await; std::future::pending().await } => unreachable!(),
    };
    // The run takes nothing more.
    let late = steers.steer(&req.run_id, "too late").await;
    assert_eq!(late, Steered::NotTaken);
    (steered, outcome)
}

#[derive(Clone, Copy, PartialEq)]
enum Stop {
    BeforeTheOffer,
    AfterTheOffer,
}

#[tokio::test]
async fn a_message_is_taken_when_claude_code_repeats_it() {
    for how in [
        "between tools",
        "after the answer",
        "after another",
        "with another",
    ] {
        let (steered, outcome) = steer(how, None).await;
        assert_eq!(steered, Steered::Taken, "{how}");
        assert_eq!(outcome, Ok(TurnOutcome::Done), "{how}");
    }
}

/// It is then sent at the end of the turn: at worst the agent gets it twice, but it is never lost.
#[tokio::test]
async fn another_text_that_claude_code_repeats_does_not_make_the_message_taken() {
    for how in ["only another", "changed"] {
        let (steered, outcome) = steer(how, None).await;
        assert_eq!(steered, Steered::NotTaken, "{how}");
        assert_eq!(outcome, Ok(TurnOutcome::Done), "{how}");
    }
}

#[tokio::test]
async fn a_message_that_the_agent_did_not_get_is_not_taken_and_is_no_error_of_the_turn() {
    // Antigravity does not know the method. The third answers `injected` and says nothing more before
    // the turn ends.
    for how in ["no turn runs", "unknown", "silent"] {
        let (steered, outcome) = steer(how, None).await;
        assert_eq!(steered, Steered::NotTaken, "{how}");
        assert_eq!(outcome, Ok(TurnOutcome::Done), "{how}");
    }
    let (steered, outcome) = steer("crash", None).await;
    assert_eq!(steered, Steered::NotTaken);
    assert!(outcome.unwrap_err().ends_with("boom: no space left"));
}

#[tokio::test]
async fn a_message_that_meets_a_stop_is_not_taken() {
    let (steered, outcome) = steer("stopped", Some(Stop::AfterTheOffer)).await;
    assert_eq!(steered, Steered::NotTaken);
    assert_eq!(outcome, Ok(TurnOutcome::Interrupted));
    // Claude Code would work on it after the stop, so it is not even asked.
    let (steered, outcome) = steer("after a stop", Some(Stop::BeforeTheOffer)).await;
    assert_eq!(steered, Steered::NotTaken);
    assert_eq!(outcome, Ok(TurnOutcome::Interrupted));
}
