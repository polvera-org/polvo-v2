//! The limits of a subscription, from the turn that reads them to the answer for the Overview.

mod support;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use polvo::runtime::RoutedRuntime;
use polvo::storage::Storage;
use polvo::turns::Turns;
use polvo::types::{EventEnvelope, LimitPeriod, LimitWindow};
use serde_json::{Value, json};
use support::Fixture;
use tokio::sync::broadcast::Receiver;

const LIMIT: Duration = Duration::from_secs(20);

fn add_account(storage: &Storage, provider: &str, alias: &str) {
    storage
        .upsert_provider_account(provider, alias, "sealed", None, 2000, "USD", None)
        .unwrap();
}

fn window(models: Option<&str>, period: LimitPeriod, used: f64, resets_at: &str) -> LimitWindow {
    LimitWindow {
        models: models.map(Into::into),
        period,
        used_percent: used,
        resets_at: Some(resets_at.parse::<DateTime<Utc>>().unwrap()),
        read_at: Utc::now(),
    }
}

/// The limits as the page gets them, without the time they were read.
async fn limits(fx: &Fixture) -> Value {
    let uri = format!("/api/v1/spaces/{}/usage", fx.space_id);
    let (_, body) = fx.http("GET", &uri, None).await;
    assert!(!body.to_string().contains("secret"), "{body}");
    let mut limits = body["limits"].clone();
    for account in limits.as_array_mut().unwrap() {
        for window in account["windows"].as_array_mut().unwrap() {
            let read_at = window.as_object_mut().unwrap().remove("read_at").unwrap();
            assert!(read_at.is_string());
        }
    }
    limits
}

async fn wait_for(events: &mut Receiver<EventEnvelope>, kind: &str) {
    let seen = async { while events.recv().await.unwrap().kind != kind {} };
    tokio::time::timeout(LIMIT, seen).await.expect(kind);
}

/// Runs a turn to its end with the real runtime and a stand-in for the coding agent.
async fn turn(fx: &Fixture, turns: &Turns, id: &str, harness: &str, text: &str) {
    let uri = format!("/api/v1/spaces/{}/agents/polvo", fx.space_id);
    fx.http("PATCH", &uri, Some(json!({ "harness": harness })))
        .await;
    let mut events = fx.storage.event_streams.subscribe(&fx.space_id);
    let queued = fx
        .storage
        .enqueue_send(&fx.space_id, "me", &id.into(), &fx.thread_id, text, id)
        .unwrap();
    turns.start(&fx.space_id, &fx.thread_id, text.into(), queued);
    wait_for(&mut events, "run.finished").await;
}

fn times_asked(login: &Path) -> usize {
    std::fs::read_to_string(login.join("asked")).map_or(0, |asked| asked.lines().count())
}

fn live(fx: &Fixture) -> (Turns, PathBuf) {
    let turns = Turns::new(
        fx.storage.clone(),
        Arc::new(RoutedRuntime::new(fx.live_runtime())),
        polvo::workflows::TURN_HOOKS,
        fx.services.data_dir.clone(),
    );
    let login = fx.services.data_dir.join("oauth/antigravity");
    std::fs::create_dir_all(&login).unwrap();
    (turns, login)
}

/// The only test here with turns, because it sets environment variables.
#[test]
fn a_turn_brings_the_limits_of_its_account() {
    let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
    // SAFETY: the other tests of this process do not read the environment.
    unsafe {
        std::env::set_var(
            "POLVO_ACP_COMMAND",
            format!("python3 {fixtures}/fake_acp.py"),
        );
        std::env::set_var("POLVO_SANDBOX_COMMAND", format!("{fixtures}/fake_agy.sh"));
    }
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let fx = Fixture::new(0);
        let (turns, login) = live(&fx);
        let mut events = fx.storage.event_streams.subscribe(&fx.space_id);

        // Without an account there is nothing to keep a reading with, so nobody is asked.
        turn(&fx, &turns, "r1", "antigravity", "hello").await;
        add_account(&fx.storage, "claude", "Work");
        add_account(&fx.storage, "antigravity", "Google");
        turn(&fx, &turns, "r2", "claude", "say the limits").await;
        let claude = json!({ "provider": "claude", "alias": "Work", "windows": [
            { "period": "week", "used_percent": 29.0, "resets_at": "2099-01-01T00:00:00Z" },
        ]});
        assert_eq!(limits(&fx).await, json!([claude]));
        assert_eq!(times_asked(&login), 0);

        // The turn ends before Antigravity answers.
        turn(&fx, &turns, "r3", "antigravity", "hello").await;
        assert_eq!(limits(&fx).await, json!([claude]));
        wait_for(&mut events, "limits.changed").await;
        let google = json!({ "provider": "antigravity", "alias": "Google", "windows": [
            { "models": "Gemini", "period": "five_hours", "used_percent": 1.5, "resets_at": "2099-01-01T09:00:00Z" },
            { "models": "Gemini", "period": "week", "used_percent": 0.4, "resets_at": "2099-01-04T09:00:00Z" },
            { "models": "Claude and GPT", "period": "week", "used_percent": 0.0 },
        ]});
        assert_eq!(limits(&fx).await, json!([google, claude]));

        // Within five minutes it is not asked again.
        turn(&fx, &turns, "r4", "antigravity", "hello").await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(times_asked(&login), 1);

        // Another server, so that it asks again. The command fails; the turn and the reading stay.
        let fx = Fixture::new(0);
        let (turns, login) = live(&fx);
        std::fs::write(login.join("fail"), "").unwrap();
        add_account(&fx.storage, "antigravity", "Google");
        let last = window(Some("Gemini"), LimitPeriod::Week, 7.0, "2099-01-04T09:00:00Z");
        fx.storage.save_limits("antigravity", "Google", &[last]).unwrap();
        let before = limits(&fx).await;
        turn(&fx, &turns, "r1", "antigravity", "hello").await;
        let asked = async {
            while times_asked(&login) == 0 {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(LIMIT, asked).await.unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(limits(&fx).await, before);
    });
}

#[tokio::test]
async fn a_reading_replaces_the_limits_it_names_and_keeps_the_others_until_they_reset() {
    let fx = Fixture::new(0);
    let storage = &fx.storage;
    let save = |alias: &str, windows: &[LimitWindow]| {
        storage.save_limits("claude", alias, windows).unwrap();
    };
    let used = async || {
        let limits = limits(&fx).await;
        let windows = limits[0]["windows"].as_array().cloned().unwrap_or_default();
        windows
            .iter()
            .map(|w| format!("{} {} {}", w["models"], w["period"], w["used_percent"]))
            .collect::<Vec<_>>()
    };
    let later = "2099-01-04T09:00:00Z";
    // An account that is gone has nowhere to keep a reading.
    save("Work", &[window(None, LimitPeriod::Week, 1.0, later)]);
    assert_eq!(limits(&fx).await, json!([]));

    add_account(storage, "claude", "Work");
    save(
        "Work",
        &[
            window(Some("Fable"), LimitPeriod::Week, 14.0, later),
            window(None, LimitPeriod::FiveHours, 80.0, "2020-01-01T00:00:00Z"),
            window(None, LimitPeriod::Week, 29.0, later),
        ],
    );
    // A turn that names no account used the first one.
    save("claude", &[window(None, LimitPeriod::Week, 31.0, later)]);
    assert_eq!(
        used().await,
        [r#"null "week" 31.0"#, r#""Fable" "week" 14.0"#]
    );

    // Somebody else may have signed in, and a new name for the login changes it for both.
    for alias in ["Work", "Studio"] {
        save("Work", &[window(None, LimitPeriod::Week, 31.0, later)]);
        add_account(storage, "claude", alias);
        assert_eq!(limits(&fx).await, json!([]));
    }
}
