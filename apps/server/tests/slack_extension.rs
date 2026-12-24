//! The Slack extension that comes with Polvo: `slack.post` against a stand-in for Slack's API.
//! The stand-in for the sandbox runs `actions/post.py` on the host, so the tests need `python3`.

use std::future::pending;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Mutex, OnceLock};

use polvo::extensions::{ActionCall, ActionOutcome, run_action, write_built_in};
use serde_json::{Value, json};

const TOKEN: &str = "xoxb-made-up-token";

/// What the stand-in for Slack was sent: the path, the `Authorization` header and the body.
static SENT: Mutex<Vec<(String, String, Value)>> = Mutex::new(Vec::new());

/// Starts the stand-in for Slack once for all tests, and points `post.py` at it. It takes a
/// message as Slack does, and refuses one for a channel whose name is an error code. Two
/// channels take one message and then fail: `C-BUSY` with HTTP 429, and `C-GONE` by closing the
/// connection without an answer.
fn fake_slack() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let sandbox = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/fake_action_sandbox.sh"
        );
        // SAFETY: set once, before any test starts a program.
        unsafe {
            std::env::set_var("SLACK_API_URL", url);
            std::env::set_var("POLVO_SANDBOX_COMMAND", sandbox);
        }
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let (mut first, mut auth, mut length) = (String::new(), String::new(), 0);
                reader.read_line(&mut first).unwrap();
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    let Some((name, value)) = line.trim().split_once(": ") else {
                        break;
                    };
                    match name.to_ascii_lowercase().as_str() {
                        "authorization" => auth = value.to_string(),
                        "content-length" => length = value.parse().unwrap(),
                        _ => {}
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let body: Value = serde_json::from_slice(&body).unwrap();
                let channel = body["channel"].as_str().unwrap_or_default().to_string();
                let path = first.split(' ').nth(1).unwrap_or_default().to_string();
                let mut sent = SENT.lock().unwrap();
                let before = sent.iter().filter(|(_, _, b)| b["channel"] == channel);
                let again = before.count() > 0;
                if again && channel == "C-GONE" {
                    sent.push((path, auth, body));
                    continue;
                }
                if again && channel == "C-BUSY" {
                    sent.push((path, auth, body));
                    let head = "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 1";
                    write!(stream, "{head}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").unwrap();
                    continue;
                }
                let answer = match channel.strip_prefix("C-") {
                    Some(_) => json!({ "ok": true, "channel": channel, "ts": format!("17.{}", sent.len()) }),
                    // A broken Slack that repeats the token: Polvo masks it.
                    None if channel == "echo" => json!({ "ok": false, "error": auth }),
                    None => json!({ "ok": false, "error": channel, "needed": "chat:write" }),
                };
                sent.push((path, auth, body));
                let answer = answer.to_string();
                let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close";
                write!(stream, "{head}\r\nContent-Length: {}\r\n\r\n{answer}", answer.len()).unwrap();
            }
        });
    });
}

async fn post(
    input: Value,
    results: &[(&str, &str)],
    settings: Value,
) -> Result<ActionOutcome, String> {
    post_as(TOKEN, input, results, settings).await
}

/// Runs `slack.post` as Polvo does, from a data folder that a start wrote.
async fn post_as(
    token: &str,
    input: Value,
    results: &[(&str, &str)],
    settings: Value,
) -> Result<ActionOutcome, String> {
    fake_slack();
    let tmp = tempfile::tempdir().unwrap();
    write_built_in(tmp.path()).unwrap();
    let call = ActionCall {
        input,
        results: results
            .iter()
            .map(|(step, text)| (step.to_string(), text.to_string()))
            .collect(),
        settings,
        credentials: [("bot_token".to_string(), token.to_string())].into(),
        ..ActionCall::default()
    };
    let name = "slack.post".parse().unwrap();
    let ran = run_action(tmp.path(), true, &name, &call, || Ok(()), pending()).await;
    ran.map_err(|err| format!("{err:#}"))
}

/// The messages that the channel got, in order. Each test has channels of its own.
fn sent_to(channel: &str) -> Vec<Value> {
    let sent = SENT.lock().unwrap();
    let to_channel = sent
        .iter()
        .filter(|(_, _, body)| body["channel"] == channel);
    to_channel.map(|(_, _, body)| body.clone()).collect()
}

#[tokio::test]
async fn it_posts_the_text_to_the_channel_with_the_bot_token() {
    let input = json!({ "text": "The **build** is green.", "channel": "C-BUILDS" });
    let answer = post(input, &[], json!({ "channel": "C-OTHER" }))
        .await
        .unwrap();
    let sent = sent_to("C-BUILDS");
    assert_eq!(
        sent,
        [json!({ "channel": "C-BUILDS", "markdown_text": "The **build** is green." })]
    );
    let all = SENT.lock().unwrap().clone();
    let (path, auth, _) = all
        .iter()
        .find(|(_, _, body)| body["channel"] == "C-BUILDS")
        .unwrap();
    assert_eq!(
        (path.as_str(), auth.as_str()),
        ("/chat.postMessage", "Bearer xoxb-made-up-token")
    );
    let ActionOutcome::Done(answer) = answer else {
        panic!("skipped");
    };
    assert_eq!(answer["ok"], true);
    assert_eq!(answer["channel"], "C-BUILDS");
    assert_eq!(answer["parts"], 1);
    assert!(answer["ts"].as_str().unwrap().starts_with("17."));
    assert!(!answer.to_string().contains(TOKEN));
    assert!(sent_to("C-OTHER").is_empty());
}

#[tokio::test]
async fn a_step_posts_the_result_before_it_into_a_thread_of_the_default_channel() {
    let settings = json!({ "channel": "C-DEFAULT" });
    let input = json!({ "thread": "1712345678.123456" });
    post(input, &[("answer", "Done.")], settings.clone())
        .await
        .unwrap();
    assert_eq!(
        sent_to("C-DEFAULT"),
        [
            json!({ "channel": "C-DEFAULT", "markdown_text": "Done.", "thread_ts": "1712345678.123456" })
        ]
    );

    // With two steps before it, the input names one. Text of the input comes first.
    let results = [("answer", "Done."), ("review", "Fine.")];
    let settings = json!({ "channel": "C-NAMED" });
    post(json!({ "result": "review" }), &results, settings.clone())
        .await
        .unwrap();
    post(
        json!({ "result": "review", "text": "Mine." }),
        &results,
        settings.clone(),
    )
    .await
    .unwrap();
    let texts: Vec<Value> = sent_to("C-NAMED")
        .into_iter()
        .map(|m| m["markdown_text"].clone())
        .collect();
    assert_eq!(texts, ["Fine.", "Mine."]);
    let unclear = post(json!({}), &results, settings.clone())
        .await
        .unwrap_err();
    assert!(
        unclear.contains("Name one step as `result` in the input: answer, review"),
        "{unclear}"
    );
    let unknown = post(json!({ "result": "build" }), &results, settings.clone())
        .await
        .unwrap_err();
    assert!(unknown.contains("names the step build"), "{unknown}");
    // An input that is no object has none of the keys.
    post(
        json!("Summarise the week"),
        &[("answer", "A good week.")],
        json!({ "channel": "C-RUN" }),
    )
    .await
    .unwrap();
    assert_eq!(sent_to("C-RUN")[0]["markdown_text"], "A good week.");
}

#[tokio::test]
async fn a_long_text_is_posted_whole_as_several_messages() {
    let line = format!("{}\n", "word ".repeat(60).trim_end());
    let text = format!("{}{}", line.repeat(80), "é".repeat(12_000));
    let input = json!({ "text": text, "channel": "C-LONG", "thread": "5.5" });
    let answer = post(input, &[], json!({})).await.unwrap();
    let sent = sent_to("C-LONG");
    let parts: Vec<&str> = sent
        .iter()
        .map(|m| m["markdown_text"].as_str().unwrap())
        .collect();
    assert_eq!(parts.concat(), text);
    assert_eq!(parts.len(), 4);
    assert!(parts.iter().all(|part| part.chars().count() <= 10_000));
    // A cut is after a line break where the text has one.
    assert!(parts[0].ends_with("word\n") && parts[1].ends_with("word\n"));
    assert!(sent.iter().all(|m| m["thread_ts"] == "5.5"));
    let ActionOutcome::Done(answer) = answer else {
        panic!("skipped");
    };
    assert_eq!(answer["parts"], 4);
    assert_eq!(answer["ts"], sent_ts_of_first("C-LONG"));
}

/// The stand-in numbers its answers by what it was sent before.
fn sent_ts_of_first(channel: &str) -> String {
    let sent = SENT.lock().unwrap();
    let at = sent
        .iter()
        .position(|(_, _, body)| body["channel"] == channel)
        .unwrap();
    format!("17.{at}")
}

#[tokio::test]
async fn an_error_of_slack_names_its_code_and_never_the_token() {
    let refused = |channel: &'static str| async move {
        post(
            json!({ "text": "Hello", "channel": channel }),
            &[],
            json!({}),
        )
        .await
        .unwrap_err()
    };
    let error = refused("channel_not_found").await;
    assert!(
        error.starts_with("slack.post failed: Slack refused the message: channel_not_found."),
        "{error}"
    );
    assert!(error.contains("Use the id of the channel"), "{error}");
    let error = refused("not_in_channel").await;
    assert!(error.contains("not_in_channel. Invite the bot"), "{error}");
    let error = refused("missing_scope").await;
    assert!(error.contains("needs the scope chat:write"), "{error}");
    let error = refused("echo").await;
    assert_eq!(
        error,
        "slack.post failed: Slack refused the message: Bearer ***."
    );
    for channel in [
        "channel_not_found",
        "not_in_channel",
        "missing_scope",
        "echo",
    ] {
        assert_eq!(sent_to(channel).len(), 1, "nothing is tried again");
    }

    let error = post(json!({ "text": "Hello" }), &[], json!({}))
        .await
        .unwrap_err();
    assert!(error.contains("No channel"), "{error}");
    let error = post(
        json!({ "text": "Hi", "channel": "C-TS", "thread": 1712345678.123456 }),
        &[],
        json!({}),
    )
    .await;
    assert!(error.unwrap_err().contains("`thread` must be the `ts`"));
    assert!(sent_to("C-TS").is_empty());

    // A `result` that is no id, and a channel of nothing but space, which is no channel.
    let error = post(
        json!({ "result": ["answer"] }),
        &[("answer", "Done.")],
        json!({}),
    )
    .await;
    let error = error.unwrap_err();
    assert!(
        error.contains("`result` must be the id of a step"),
        "{error}"
    );
    let error = post(json!({ "text": "Hi", "channel": "  " }), &[], json!({})).await;
    assert!(error.unwrap_err().contains("No channel"));
    let settings = json!({ "channel": " C-SPACED\n" });
    post(json!({ "text": "Hi", "channel": "  " }), &[], settings)
        .await
        .unwrap();
    assert_eq!(sent_to("C-SPACED").len(), 1);
}

#[tokio::test]
async fn a_part_that_fails_says_what_was_posted_before_it() {
    let line = format!("{}\n", "word ".repeat(60).trim_end());
    let text = line.repeat(80);
    for (channel, why) in [
        (
            "C-BUSY",
            "Slack refused the message: ratelimited. Slack takes about one message a second in a channel. Wait before the next.",
        ),
        (
            "C-GONE",
            "Slack did not answer, or not with JSON. The message may be posted.",
        ),
    ] {
        let input = json!({ "text": text, "channel": channel });
        let error = post(input, &[], json!({})).await.unwrap_err();
        let sent = sent_to(channel);
        assert_eq!(sent.len(), 2, "nothing is tried again, and no later part");
        let posted = sent[0]["markdown_text"].as_str().unwrap().chars().count();
        let ts = sent_ts_of_first(channel);
        assert_eq!(
            error,
            format!(
                "slack.post failed: Part 2 of 3 of the text failed. {why} The 1 before it is posted: the first {posted} characters of the text, in {channel}, the first message with the ts {ts}."
            )
        );
        assert!(text.starts_with(sent[0]["markdown_text"].as_str().unwrap()));
    }
}

#[tokio::test]
async fn a_token_that_cannot_be_a_header_fails_before_any_request() {
    let input = json!({ "text": "Hello", "channel": "C-TOKEN" });
    let error = post_as("xoxb-line1\nline2", input, &[], json!({})).await;
    let error = error.unwrap_err();
    assert!(
        error.contains("The bot token") && error.contains("Nothing was posted."),
        "{error}"
    );
    assert!(!error.contains("may be posted"), "{error}");
    assert!(sent_to("C-TOKEN").is_empty());
}

#[tokio::test]
async fn it_skips_when_there_is_no_text() {
    let settings = json!({ "channel": "C-QUIET" });
    for (input, results) in [
        (json!({ "text": " \n" }), vec![]),
        (json!({}), vec![]),
        (json!({ "result": "answer" }), vec![("answer", "")]),
        (Value::Null, vec![("answer", "\n")]),
    ] {
        let answer = post(input, &results, settings.clone()).await.unwrap();
        assert_eq!(
            answer,
            ActionOutcome::Skipped("there is no text to post".into())
        );
    }
    assert!(sent_to("C-QUIET").is_empty());
}
