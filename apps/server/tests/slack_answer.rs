//! The whole way of a message in Slack: a signed request to the webhook, `receive.py`, the
//! example workflow `answer-in-slack`, and `post.py`, which answers where the message came from.
//! Slack's API and the sandbox are stand-ins, and the model is scripted.

mod support;

use std::time::Duration;

use axum::body::Body;
use chrono::Utc;
use http::StatusCode;
use polvo::extensions::write_built_in;
use polvo::workflows::dispatch_events;
use rusqlite::Connection;
use sandcrab_workflow::{RunFilter, RunRecord, RunState};
use serde_json::{Value, json};
use support::fake_slack::{fake_slack, sent_to};
use support::{Fixture, signature, signed_request, wait_until};
use tower::ServiceExt;

const SECRET: &str = "made-up-signing-secret";

struct Slack {
    fx: Fixture,
    path: String,
    requests: usize,
}

impl Slack {
    /// A space that connected the Slack that comes with Polvo, allowed U1, and turned the example
    /// on for both events as the owner does: read, then approved.
    async fn new() -> Self {
        fake_slack();
        let fx = Fixture::new(5);
        let data_dir = fx.services.data_dir.clone();
        write_built_in(&data_dir).unwrap();
        let workflows = fx.space_dir.join("workflows");
        std::fs::create_dir_all(&workflows).unwrap();
        std::fs::copy(
            data_dir.join("extensions/slack/workflows/answer-in-slack.yaml"),
            workflows.join("answer-in-slack.yaml"),
        )
        .unwrap();
        let connection = json!({
            "credentials": { "bot_token": "xoxb-made-up-token", "signing_secret": SECRET },
            "settings": { "channel": "C-DEFAULT" },
        });
        call(&fx, "PUT", "", Some(connection)).await;
        call(&fx, "PUT", "/allowlist/U1", None).await;
        for event in ["slack.mention", "slack.dm"] {
            let path = format!("/events/{event}/workflows/answer-in-slack");
            let read = call(&fx, "GET", &format!("{path}?agent_id=polvo"), None).await;
            let approval = json!({ "agent_id": "polvo", "sha256": read["sha256"] });
            let rules = call(&fx, "PUT", &path, Some(approval)).await;
            let on = rules["subscriptions"].as_array().unwrap();
            assert!(on.iter().all(|on| on["state"] == "approved"), "{rules}");
        }
        let token = (fx.storage).webhook_token(&fx.space_id, &"slack".parse().unwrap());
        let path = format!("/webhooks/{}", token.unwrap().unwrap());
        tokio::spawn(dispatch_events(fx.turns.clone()));
        Self {
            fx,
            path,
            requests: 0,
        }
    }

    /// Slack sends one event, and Polvo is done with it.
    async fn send(&mut self, event: Value) {
        self.requests += 1;
        let body = json!({
            "type": "event_callback",
            "team_id": "T1",
            "event_id": format!("Ev{}", self.requests),
            "event": event,
            "authorizations": [{ "team_id": "T1", "user_id": "UBOT", "is_bot": true }],
        });
        let (body, time) = (body.to_string(), Utc::now().timestamp());
        let signed = signature(SECRET, time, body.as_bytes());
        let request = signed_request(&self.path, time, &signed, Body::from(body));
        let answer = self.fx.app.clone().oneshot(request).await.unwrap();
        assert_eq!(answer.status(), StatusCode::OK);
        let db = Connection::open(self.fx.services.data_dir.join("polvo.sqlite3")).unwrap();
        wait_until(Duration::from_secs(20), || {
            let done = "SELECT COUNT(*) FROM received_events WHERE state = 'done'";
            let done: i64 = db.query_row(done, [], |row| row.get(0)).unwrap();
            done as usize == self.requests
        })
        .await;
    }

    /// The run that started last.
    fn last_run(&self) -> RunRecord {
        let engine = self.fx.turns.workflows().unwrap();
        let run = engine.runs(&RunFilter::default()).unwrap().remove(0);
        assert_eq!(run.state, RunState::Done, "{run:?}");
        run
    }
}

async fn call(fx: &Fixture, method: &str, path: &str, body: Option<Value>) -> Value {
    let uri = format!("/api/v1/spaces/{}/extensions/slack{path}", fx.space_id);
    let (status, answer) = fx.http(method, &uri, body).await;
    assert_eq!(status, StatusCode::OK, "{method} {path}: {answer}");
    answer
}

fn mention(user: &str, ts: &str) -> Value {
    json!({
        "type": "app_mention", "user": user, "text": "<@UBOT> is the build green?",
        "ts": ts, "team": "T1", "channel": "C-TEAM",
    })
}

fn direct_message(ts: &str) -> Value {
    json!({
        "type": "message", "channel_type": "im", "user": "U1", "text": "Hello",
        "ts": ts, "team": "T1", "channel": "C-DIRECT",
    })
}

fn in_thread(mut event: Value, thread: &str) -> Value {
    event["thread_ts"] = thread.into();
    event
}

#[tokio::test]
async fn a_message_in_slack_is_answered_where_it_came_from() {
    let mut slack = Slack::new().await;

    // The answer to a mention in a channel starts a thread under it.
    slack.send(mention("U1", "17.1")).await;
    let first = slack.last_run();
    let answer = first.steps[0].output.clone().unwrap();
    assert!(!answer.trim().is_empty());
    assert_eq!(
        sent_to("C-TEAM"),
        [json!({ "channel": "C-TEAM", "markdown_text": answer, "thread_ts": "17.1" })]
    );

    // A mention in that thread goes on in the same chat, and is answered in the thread.
    slack.send(in_thread(mention("U1", "17.9"), "17.1")).await;
    assert_eq!(slack.last_run().origin, first.origin);
    let sent = sent_to("C-TEAM");
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1]["thread_ts"], "17.1");

    // A direct message is answered in the direct message, and one in a thread in its thread.
    slack.send(direct_message("18.1")).await;
    let direct = slack.last_run();
    assert_ne!(direct.origin, first.origin);
    let answer = direct.steps[0].output.clone().unwrap();
    assert_eq!(
        sent_to("C-DIRECT"),
        [json!({ "channel": "C-DIRECT", "markdown_text": answer })]
    );
    slack.send(in_thread(direct_message("18.9"), "18.1")).await;
    assert_eq!(slack.last_run().origin, direct.origin);
    assert_eq!(sent_to("C-DIRECT")[1]["thread_ts"], "18.1");

    // Someone who is not allowed gets no answer, and neither does the bot itself.
    slack.send(mention("U2", "19.1")).await;
    slack.send(mention("UBOT", "19.2")).await;
    assert_eq!(sent_to("C-TEAM").len(), 2);
    let rules = call(&slack.fx, "GET", "/events", None).await;
    assert_eq!(rules["last_error"], Value::Null);
    let refused = &rules["senders"][1];
    assert_eq!(
        (&refused["id"], &refused["allowed"]),
        (&json!("U2"), &json!(false))
    );
    // Nothing went to the default channel of the settings.
    assert!(sent_to("C-DEFAULT").is_empty());
}
