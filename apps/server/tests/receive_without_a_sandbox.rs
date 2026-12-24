//! A sandbox that cannot start, as when Docker is not up yet after a reboot, loses no message. In a
//! file of its own, because the stand-in for the sandbox is one for the whole process.

mod support;

use std::os::unix::fs::symlink;
use std::time::Duration;

use http::StatusCode;
use polvo::types::{EventRules, ExtensionId};
use polvo::workflows::dispatch_events;
use rusqlite::Connection;
use serde_json::json;
use support::{Fixture, wait_until};

const SOON: Duration = Duration::from_secs(10);

#[tokio::test]
async fn a_message_waits_until_the_sandbox_can_start_and_only_a_failed_program_drops_it() {
    let fx = Fixture::new(5);
    let sandbox = fx.tmp.path().join("sandbox");
    // SAFETY: the only test of this process.
    unsafe { std::env::set_var("POLVO_SANDBOX_COMMAND", &sandbox) };
    let dir = fx.services.data_dir.join("extensions/slack");
    std::fs::create_dir_all(&dir).unwrap();
    let manifest = "api: 0
title: Slack
credentials: [{ key: secret, label: Signing secret }]
webhook: { signing: slack-v0, secret: secret }
events: { mention: { description: Someone mentions the bot } }
receive: { run: [sh, receive.sh] }
";
    std::fs::write(dir.join("extension.yaml"), manifest).unwrap();
    // It fails for one message, and has nothing to say about the others.
    let receive = "if grep -q broken; then echo 'cannot read it' >&2; exit 1; fi; echo null";
    std::fs::write(dir.join("receive.sh"), receive).unwrap();
    let uri = format!("/api/v1/spaces/{}/extensions/slack", fx.space_id);
    let secret = json!({ "credentials": { "secret": "made-up" } });
    let (status, answer) = fx.http("PUT", &uri, Some(secret)).await;
    assert_eq!(status, StatusCode::OK, "{answer}");

    let slack: ExtensionId = "slack".parse().unwrap();
    let save = |key: &str, body: &str| {
        let saved = (fx.storage).save_received_event(&fx.space_id, &slack, key, "{}", body);
        assert!(saved.unwrap());
        fx.turns.events_due.notify_one();
    };
    let db = Connection::open(fx.services.data_dir.join("polvo.sqlite3")).unwrap();
    let saved = || -> Vec<(String, String)> {
        let mut rows = db
            .prepare("SELECT state, body FROM received_events ORDER BY id")
            .unwrap();
        let rows = rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
        rows.unwrap().collect::<Result<_, _>>().unwrap()
    };
    let rules = || -> EventRules {
        let rules = fx.storage.event_rules(&fx.space_id, &slack);
        rules.unwrap().unwrap()
    };
    let row = |state: &str, body: &str| (state.to_string(), body.to_string());

    save("1", "first");
    save("2", "broken");
    tokio::spawn(dispatch_events(fx.turns.clone()));
    wait_until(SOON, || rules().waiting_error.is_some()).await;
    let error = rules().waiting_error.unwrap();
    assert!(error.contains("receive could not run: "), "{error}");
    assert_eq!(rules().last_error, None, "nothing failed");
    // Another look, and still no sandbox.
    save("3", "third");
    tokio::time::sleep(Duration::from_millis(200)).await;
    let waiting = ["first", "broken", "third"].map(|body| row("received", body));
    assert_eq!(saved(), waiting);

    // Docker is up.
    let stand_in = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/fake_action_sandbox.sh"
    );
    symlink(stand_in, &sandbox).unwrap();
    fx.turns.events_due.notify_one();
    wait_until(SOON, || saved() == [(); 3].map(|()| row("done", ""))).await;
    let error = rules().last_error.unwrap();
    assert!(error.ends_with("receive failed: cannot read it"), "{error}");
    assert_eq!(rules().waiting_error, None, "nothing waits any more");
}
