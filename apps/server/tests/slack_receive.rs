//! The `receive.py` of the Slack extension that comes with Polvo, through `run_receive`, with
//! payloads in the shape of Slack's Events API. The stand-in for the sandbox runs it on the
//! host, so the tests need `python3`.

use polvo::extensions::{ReceiveInput, ReceivedEvent, run_receive, write_built_in};
use serde_json::{Value, json};

const BOT: &str = "U0LAN0Z89";

/// What Slack sends around every event.
fn request(event: Value) -> Value {
    json!({
        "token": "made-up",
        "team_id": "T123ABC456",
        "context_team_id": "T123ABC456",
        "context_enterprise_id": null,
        "api_app_id": "A123ABC456",
        "event": event,
        "type": "event_callback",
        "event_id": "Ev123ABC456",
        "event_time": 1515449522,
        "authorizations": [{
            "enterprise_id": null,
            "team_id": "T123ABC456",
            "user_id": BOT,
            "is_bot": true,
            "is_enterprise_install": false,
        }],
        "is_ext_shared_channel": false,
        "event_context": "4-made-up",
    })
}

/// As in Slack's documentation, which shows no `channel_type`.
fn mention() -> Value {
    request(json!({
        "type": "app_mention",
        "user": "U061F7AUR",
        "text": format!("<@{BOT}> is it everything a river should be?"),
        "ts": "1515449522.000016",
        "team": "T123ABC456",
        "channel": "C123ABC456",
        "event_ts": "1515449522000016",
    }))
}

fn direct_message() -> Value {
    request(json!({
        "type": "message",
        "channel": "D024BE91L",
        "user": "U2147483697",
        "text": "Hello hello can you hear me?",
        "ts": "1355517523.000005",
        "team": "T123ABC456",
        "event_ts": "1355517523.000005",
        "channel_type": "im",
    }))
}

/// `payload` with these keys of its `event` set.
fn with(mut payload: Value, keys: Value) -> Value {
    for (key, value) in keys.as_object().unwrap() {
        payload["event"][key] = value.clone();
    }
    payload
}

async fn received(payload: &Value) -> Option<ReceivedEvent> {
    received_with(payload, &[]).await
}

async fn received_with(payload: &Value, headers: &[(&str, &str)]) -> Option<ReceivedEvent> {
    let sandbox = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/fake_action_sandbox.sh"
    );
    // SAFETY: every test of this process sets the same value.
    unsafe { std::env::set_var("POLVO_SANDBOX_COMMAND", sandbox) };
    let tmp = tempfile::tempdir().unwrap();
    write_built_in(tmp.path()).unwrap();
    let input = ReceiveInput {
        headers: headers
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect(),
        body: payload.to_string(),
    };
    run_receive(tmp.path(), &"slack".parse().unwrap(), &input)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_mention_is_an_event_without_the_mention_of_the_bot() {
    assert_eq!(
        received(&mention()).await.unwrap(),
        ReceivedEvent {
            event: "slack.mention".parse().unwrap(),
            id: "Ev123ABC456".into(),
            conversation: "C123ABC456:1515449522.000016".into(),
            from: "U061F7AUR".into(),
            text: "is it everything a river should be?".into(),
            data: json!({ "channel": "C123ABC456", "thread": "1515449522.000016" }),
            restricted: true,
        }
    );

    // The mention of someone else stays, and so does every language.
    let text = format!("<@U2147483697> 你好 🐙\n<@{BOT}>");
    let event = received(&with(mention(), json!({ "text": text }))).await;
    assert_eq!(event.unwrap().text, "<@U2147483697> 你好 🐙");
}

#[tokio::test]
async fn a_mention_in_a_thread_belongs_to_the_conversation_that_started_it() {
    let first = received(&mention()).await.unwrap();
    let reply = json!({ "ts": "1515449600.000200", "thread_ts": "1515449522.000016" });
    let reply = received(&with(mention(), reply)).await.unwrap();
    assert_eq!(reply.conversation, first.conversation);
    assert_eq!(reply.data, first.data);

    let another = with(mention(), json!({ "ts": "1515449700.000300" }));
    let another = received(&another).await.unwrap();
    assert_ne!(another.conversation, first.conversation);
}

#[tokio::test]
async fn direct_messages_of_a_channel_are_one_conversation_and_always_restricted() {
    assert_eq!(
        received(&direct_message()).await.unwrap(),
        ReceivedEvent {
            event: "slack.dm".parse().unwrap(),
            id: "Ev123ABC456".into(),
            conversation: "D024BE91L".into(),
            from: "U2147483697".into(),
            text: "Hello hello can you hear me?".into(),
            data: json!({ "channel": "D024BE91L" }),
            restricted: true,
        }
    );

    // In a thread the answer goes there, and the conversation is the same.
    let reply = json!({ "ts": "1355517600.000009", "thread_ts": "1355517523.000005" });
    let reply = received(&with(direct_message(), reply)).await.unwrap();
    assert_eq!(reply.conversation, "D024BE91L");
    assert_eq!(
        reply.data,
        json!({ "channel": "D024BE91L", "thread": "1355517523.000005" })
    );
}

#[tokio::test]
async fn messages_of_bots_and_of_the_app_itself_are_dropped() {
    let mut old_bot = direct_message();
    old_bot["event"] = json!({
        "type": "message",
        "subtype": "bot_message",
        "ts": "1358877455.000010",
        "text": "Pushing is the answer",
        "bot_id": "B123ABC456",
        "username": "github",
        "channel": "D024BE91L",
        "channel_type": "im",
    });
    assert_eq!(received(&old_bot).await, None);

    // A bot of today has a user and no subtype.
    let bot = json!({ "bot_id": "B123ABC456", "bot_profile": { "id": "B123ABC456" } });
    assert_eq!(received(&with(mention(), bot.clone())).await, None);
    assert_eq!(received(&with(direct_message(), bot)).await, None);

    let own = with(direct_message(), json!({ "user": BOT }));
    assert_eq!(received(&own).await, None);

    // Slack writes `"bot_id": null` for a person.
    let person = with(mention(), json!({ "bot_id": null }));
    assert!(received(&person).await.is_some());
}

#[tokio::test]
async fn edits_deletions_and_other_subtypes_are_dropped() {
    let mut changed = direct_message();
    changed["event"] = json!({
        "type": "message",
        "subtype": "message_changed",
        "hidden": true,
        "channel": "D024BE91L",
        "channel_type": "im",
        "ts": "1358878755.000001",
        "message": {
            "type": "message",
            "user": "U2147483697",
            "text": "Hello, world!",
            "ts": "1355517523.000005",
            "edited": { "user": "U2147483697", "ts": "1358878755.000001" },
        },
    });
    assert_eq!(received(&changed).await, None);
    // Also when the shape has a sender: the subtype is what drops it.
    for subtype in [
        "message_changed",
        "message_deleted",
        "channel_join",
        "a_new_one",
    ] {
        let message = with(direct_message(), json!({ "subtype": subtype }));
        assert_eq!(received(&message).await, None, "{subtype}");
    }

    let edited = json!({ "edited": { "user": "U061F7AUR", "ts": "1515449600.000000" } });
    assert_eq!(received(&with(mention(), edited)).await, None);
}

#[tokio::test]
async fn a_thread_reply_also_sent_to_the_conversation_is_a_message() {
    let reply = json!({
        "subtype": "thread_broadcast",
        "ts": "1355517600.000009",
        "thread_ts": "1355517523.000005",
        "root": { "type": "message", "text": "The first message", "ts": "1355517523.000005" },
    });
    let event = received(&with(direct_message(), reply.clone())).await;
    let event = event.unwrap();
    assert_eq!(event.text, "Hello hello can you hear me?");
    assert_eq!(event.conversation, "D024BE91L");
    assert_eq!(event.data["thread"], "1355517523.000005");
    assert!(received(&with(mention(), reply.clone())).await.is_some());

    // A bot can send one too.
    let bot = with(direct_message(), reply);
    let bot = with(bot, json!({ "bot_id": "B123ABC456" }));
    assert_eq!(received(&bot).await, None);
}

#[tokio::test]
async fn a_message_with_files_is_its_text_and_how_many_there_are() {
    let files = json!({ "files": [{ "id": "F0RDC39U1" }, { "id": "F0RDC39U2" }] });
    // Slack's page names the subtype, and its example has none.
    for subtype in [json!(null), json!("file_share")] {
        let message = with(direct_message(), files.clone());
        let message = with(message, json!({ "subtype": subtype }));
        assert_eq!(
            received(&message).await.unwrap().text,
            "Hello hello can you hear me?\n\n(Files attached: 2. Polvo cannot read them.)"
        );
        let only_files = with(message, json!({ "text": "" }));
        assert_eq!(
            received(&only_files).await.unwrap().text.trim(),
            "(Files attached: 2. Polvo cannot read them.)"
        );
    }
}

#[tokio::test]
async fn a_text_too_long_for_the_answer_is_cut_and_says_so() {
    const CUT: &str = "\n\n(The message was longer. Polvo cut the rest.)";
    // Three bytes, four bytes, and what JSON writes as two or six.
    for unit in ["好", "🐙", "\"\n", "\u{1}a"] {
        let sent = unit.repeat(40_000);
        let files = json!([{ "id": "F0RDC39U1" }]);
        let message = with(direct_message(), json!({ "text": sent, "files": files }));
        let text = received(&message).await.unwrap().text;
        let text = text
            .strip_suffix("\n\n(Files attached: 1. Polvo cannot read them.)")
            .unwrap();
        let kept = text.strip_suffix(CUT).unwrap();
        // Polvo takes the control characters out after `receive`.
        assert!(sent.replace('\u{1}', "").starts_with(kept), "{unit:?}");
        assert!(kept.len() > 7_000, "{unit:?}: {}", kept.len());
    }

    let fits = "好".repeat(20_000);
    let message = with(direct_message(), json!({ "text": fits }));
    assert_eq!(received(&message).await.unwrap().text, fits);
}

#[tokio::test]
async fn a_message_that_is_neither_a_mention_nor_direct_is_dropped() {
    let in_channel = json!({ "channel": "C123ABC456", "channel_type": "channel" });
    assert_eq!(received(&with(direct_message(), in_channel)).await, None);
    let reaction = json!({ "type": "reaction_added" });
    assert_eq!(received(&with(mention(), reaction)).await, None);
    let limited = json!({ "type": "app_rate_limited", "team_id": "T123ABC456" });
    assert_eq!(received(&limited).await, None);
}

#[tokio::test]
async fn a_mention_is_restricted_unless_slack_says_the_channel_is_the_workspaces_own() {
    let mention = || with(mention(), json!({ "channel_type": "channel" }));
    assert!(!received(&mention()).await.unwrap().restricted);
    let mut unnamed = mention();
    unnamed["event"]
        .as_object_mut()
        .unwrap()
        .remove("channel_type");
    let of_type = |kind: &str| with(mention(), json!({ "channel_type": kind }));
    let mut shared = mention();
    shared["is_ext_shared_channel"] = json!(true);
    let mut unsaid = mention();
    unsaid
        .as_object_mut()
        .unwrap()
        .remove("is_ext_shared_channel");
    let mut no_team = mention();
    no_team["event"].as_object_mut().unwrap().remove("team");
    let of_another = |key: &str| with(mention(), json!({ key: "T999OTHER" }));
    for (why, payload) in [
        ("no channel_type", unnamed),
        ("a group direct message", of_type("mpim")),
        ("maybe a group direct message", of_type("group")),
        ("shared", shared),
        ("not said", unsaid),
        ("no team", no_team),
        ("team", of_another("team")),
        ("user_team", of_another("user_team")),
        ("source_team", of_another("source_team")),
    ] {
        assert!(received(&payload).await.unwrap().restricted, "{why}");
    }
    let same = json!({ "user_team": "T123ABC456", "source_team": "T123ABC456" });
    assert!(!received(&with(mention(), same)).await.unwrap().restricted);
}

/// Slack signs a retry anew, so only the headers differ, and none of them counts.
#[tokio::test]
async fn a_retry_is_the_same_event_with_the_same_id() {
    let first = [
        ("content-type", "application/json"),
        ("x-slack-request-timestamp", "1515449522"),
        ("x-slack-signature", "v0=aa"),
    ];
    let retry = [
        ("content-type", "text/plain"),
        ("x-slack-request-timestamp", "1515449582"),
        ("x-slack-signature", "v0=bb"),
    ];
    let first = received_with(&mention(), &first).await.unwrap();
    assert_eq!(first.id, "Ev123ABC456");
    assert_eq!(received_with(&mention(), &retry).await.unwrap(), first);
}
