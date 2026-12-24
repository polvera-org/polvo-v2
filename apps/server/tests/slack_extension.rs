//! The Slack extension that comes with Polvo: `slack.post` against a stand-in for Slack's API.
//! The stand-in for the sandbox runs `actions/post.py` on the host, so the tests need `python3`.

mod support;

use std::future::pending;

use polvo::extensions::{ActionCall, ActionOutcome, run_action, write_built_in};
use serde_json::{Value, json};
use support::fake_slack::{SENT, fake_slack, sent_to};

const TOKEN: &str = "xoxb-made-up-token";

async fn post(
    input: Value,
    results: &[(&str, &str)],
    settings: Value,
) -> Result<ActionOutcome, String> {
    post_as(TOKEN, input, results, settings, Value::Null).await
}

/// In a run that a mention with this `data` started.
async fn post_for(data: Value, input: Value, settings: Value) -> Result<ActionOutcome, String> {
    post_after("slack.mention", data, input, settings).await
}

/// In a run that this event started.
async fn post_after(
    event: &str,
    data: Value,
    input: Value,
    settings: Value,
) -> Result<ActionOutcome, String> {
    let event = json!({ "event": event, "data": data });
    post_as(TOKEN, input, &[("answer", "Done.")], settings, event).await
}

/// Runs `slack.post` as Polvo does, from a data folder that a start wrote.
async fn post_as(
    token: &str,
    input: Value,
    results: &[(&str, &str)],
    settings: Value,
    event: Value,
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
        event,
        credentials: [("bot_token".to_string(), token.to_string())].into(),
    };
    let name = "slack.post".parse().unwrap();
    let ran = run_action(tmp.path(), true, &name, &call, || Ok(()), pending()).await;
    ran.map_err(|err| format!("{err:#}"))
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
async fn in_a_run_of_an_event_it_answers_where_the_message_came_from() {
    let settings = json!({ "channel": "C-EV-DEFAULT" });
    let message = |channel: &str| json!({ "channel": channel, "thread": "5.5" });
    let threads = |channel: &str| -> Vec<Value> {
        let sent = sent_to(channel).into_iter();
        sent.map(|message| message["thread_ts"].clone()).collect()
    };

    let input = json!({ "result": "answer" });
    post_for(message("C-EV"), input, settings.clone())
        .await
        .unwrap();
    // The input can name another thread of that channel, or none.
    for thread in ["6.6", ""] {
        let input = json!({ "thread": thread });
        post_for(message("C-EV"), input, settings.clone())
            .await
            .unwrap();
    }
    assert_eq!(threads("C-EV"), [json!("5.5"), json!("6.6"), Value::Null]);

    // A direct message outside a thread has none.
    let direct = json!({ "channel": "C-EV-DIRECT" });
    post_for(direct, Value::Null, settings.clone())
        .await
        .unwrap();
    assert_eq!(threads("C-EV-DIRECT"), [Value::Null]);

    // A channel that the input names wins, and the thread of the message stays behind: it is
    // one of another channel.
    let input = json!({ "channel": "C-EV-OTHER" });
    post_for(message("C-EV-LEFT"), input, settings.clone())
        .await
        .unwrap();
    assert_eq!(threads("C-EV-OTHER"), [Value::Null]);
    assert!(sent_to("C-EV-LEFT").is_empty());
}

#[tokio::test]
async fn an_event_of_another_extension_does_not_say_where_to_post() {
    let settings = json!({ "channel": "C-FOREIGN-DEFAULT" });
    for (event, data) in [
        (
            "mail.received",
            json!({ "channel": "C-FOREIGN", "thread": "5.5" }),
        ),
        (
            "slackbot.mention",
            json!({ "channel": "C-FOREIGN", "thread": "5.5" }),
        ),
        ("mail.received", json!({ "channel": 7, "thread": 5.5 })),
        ("mail.received", json!(["C-FOREIGN"])),
        ("mail.received", Value::Null),
    ] {
        post_after(event, data, Value::Null, settings.clone())
            .await
            .unwrap();
    }
    assert!(sent_to("C-FOREIGN").is_empty());
    let sent = sent_to("C-FOREIGN-DEFAULT");
    assert_eq!(sent.len(), 5);
    assert!(sent.iter().all(|message| message["thread_ts"].is_null()));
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
    let error = post_as("xoxb-line1\nline2", input, &[], json!({}), Value::Null).await;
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
