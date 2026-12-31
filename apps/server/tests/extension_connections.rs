//! A space connects an extension: settings and secrets, over HTTP.

mod support;

use http::StatusCode;
use polvo::runtime::TurnRequest;
use serde_json::{Value, json};
use support::Fixture;

const TOKEN: &str = "xoxb-made-up-token";

/// Writes `extensions/<id>/extension.yaml` in the data folder.
fn install(fx: &Fixture, id: &str, manifest: &str) {
    let dir = fx.services.data_dir.join("extensions").join(id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("extension.yaml"), manifest).unwrap();
}

fn install_slack(fx: &Fixture) {
    let manifest = "api: 0
title: Slack
credentials:
  - { key: bot_token, label: Bot token, help: It starts with xoxb- }
settings:
  - { key: channel, label: Channel }
actions:
  post: { description: Post a message, run: [python3, actions/post.py] }
";
    install(fx, "slack", manifest);
}

async fn call(fx: &Fixture, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
    let uri = format!("/api/v1/spaces/{}/extensions{path}", fx.space_id);
    fx.http(method, &uri, body).await
}

async fn list(fx: &Fixture) -> Value {
    let (status, answer) = call(fx, "GET", "", None).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    answer["extensions"].clone()
}

async fn refused(fx: &Fixture, method: &str, path: &str, body: Value) -> (StatusCode, String) {
    let (status, answer) = call(fx, method, path, Some(body)).await;
    (
        status,
        answer["error"]["code"].as_str().unwrap().to_string(),
    )
}

#[tokio::test]
async fn a_space_sees_the_installed_extensions_and_why_one_cannot_be_read() {
    let fx = Fixture::new(0);
    assert_eq!(list(&fx).await, json!([]));

    install_slack(&fx);
    install(&fx, "broken", "api: 7\ntitle: Later");
    install(&fx, "Not_An_Id", "api: 0\ntitle: Hidden");

    let extensions = list(&fx).await;
    assert_eq!(
        extensions,
        json!([
            {
                "id": "broken", "title": "broken", "state": "not_connected",
                "credentials": [], "settings": [], "actions": [], "events": [],
                "takes_webhooks": false, "has_schedules": false, "removable": true, "events_stuck": false,
                "error": "extension broken: extension.yaml has `api: 7`, and this Polvo reads only `api: 0`",
            },
            {
                "id": "slack", "title": "Slack", "state": "not_connected",
                "credentials": [{
                    "key": "bot_token", "label": "Bot token", "help": "It starts with xoxb-", "set": false, "optional": false,
                }],
                "settings": [{ "key": "channel", "label": "Channel", "value": "" }],
                "actions": [{ "name": "slack.post", "description": "Post a message" }],
                "events": [],
                "takes_webhooks": false, "has_schedules": false, "removable": true, "events_stuck": false,
            },
        ])
    );
}

#[tokio::test]
async fn a_space_connects_changes_and_removes_and_the_secret_never_comes_back() {
    let fx = Fixture::new(0);
    install_slack(&fx);

    let connect = async |body: Value| {
        let (status, answer) = call(&fx, "PUT", "/slack", Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        assert!(!answer.to_string().contains(TOKEN), "{answer}");
        answer
    };
    let slack = connect(json!({
        "credentials": { "bot_token": TOKEN },
        "settings": { "channel": " C1 " },
    }))
    .await;
    assert_eq!(slack["state"], "connected");
    assert_eq!(slack["credentials"][0]["set"], true);
    assert_eq!(slack["settings"][0]["value"], "C1");
    let listed = list(&fx).await;
    assert_eq!(listed[0], slack);

    // The page changes a setting without the secret, and the secret stays.
    let slack = connect(json!({ "settings": { "channel": "C2" } })).await;
    assert_eq!(slack["settings"][0]["value"], "C2");
    assert_eq!(slack["credentials"][0]["set"], true);

    // In the database the secret is encrypted with the key of the install.
    let slack_id = "slack".parse().unwrap();
    let stored = fx.storage.extension_connection(&fx.space_id, &slack_id);
    let stored = stored.unwrap().unwrap();
    assert_eq!(stored.settings_json, r#"{"channel":"C2"}"#);
    assert!(!stored.encrypted_credentials.contains(TOKEN));
    let credentials = fx.services.secrets.decrypt(&stored.encrypted_credentials);
    assert_eq!(
        credentials.unwrap(),
        json!({ "bot_token": TOKEN }).to_string()
    );

    // Every open page is told of a removal, also one whose answer got lost.
    let mut told = fx.storage.event_streams.subscribe(&fx.space_id);
    let (status, answer) = call(&fx, "DELETE", "/slack", None).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(told.try_recv().unwrap().kind, "extensions.changed");
    let stored = fx.storage.extension_connection(&fx.space_id, &slack_id);
    assert!(stored.unwrap().is_none());
    assert_eq!(list(&fx).await[0]["state"], "not_connected");
    assert_eq!(list(&fx).await[0]["credentials"][0]["set"], false);
    let (status, _) = call(&fx, "DELETE", "/slack", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(
        told.try_recv().is_err(),
        "told although nothing was removed"
    );
}

#[tokio::test]
async fn a_connection_that_does_not_fit_the_manifest_is_refused() {
    let fx = Fixture::new(0);
    install_slack(&fx);
    install(&fx, "broken", "api: 7\ntitle: Later");
    let token = json!({ "bot_token": TOKEN });

    for (path, body, code) in [
        ("/slack", json!({}), "invalid_connection"),
        (
            "/slack",
            json!({ "credentials": { "bot_token": " " } }),
            "invalid_connection",
        ),
        (
            "/slack",
            json!({ "credentials": token, "settings": { "team": "T1" } }),
            "invalid_connection",
        ),
        (
            "/broken",
            json!({ "credentials": token }),
            "invalid_extension",
        ),
        (
            "/missing",
            json!({ "credentials": token }),
            "invalid_extension",
        ),
        (
            "/Not_An_Id",
            json!({ "credentials": token }),
            "invalid_extension_id",
        ),
    ] {
        let answer = refused(&fx, "PUT", path, body.clone()).await;
        assert_eq!(
            answer,
            (StatusCode::BAD_REQUEST, code.to_string()),
            "{path} {body}"
        );
    }
    assert_eq!(list(&fx).await[1]["state"], "not_connected");

    let uri = "/api/v1/spaces/no-such-space/extensions";
    let (status, _) = fx.http("GET", uri, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn each_space_connects_for_itself() {
    let fx = Fixture::new(0);
    install_slack(&fx);
    let other_dir = fx.tmp.path().join("other-space");
    let body = json!({ "root_path": other_dir, "name": "Other" });
    let (status, other) = fx.http("POST", "/api/v1/spaces", Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{other}");

    let body = json!({ "credentials": { "bot_token": TOKEN } });
    let (status, answer) = call(&fx, "PUT", "/slack", Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{answer}");

    let uri = format!(
        "/api/v1/spaces/{}/extensions",
        other["id"].as_str().unwrap()
    );
    let (_, listed) = fx.http("GET", &uri, None).await;
    assert_eq!(listed["extensions"][0]["state"], "not_connected");
    let (status, _) = fx.http("DELETE", &format!("{uri}/slack"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(list(&fx).await[0]["state"], "connected");
}

#[tokio::test]
async fn a_connection_that_polvo_cannot_read_says_so_and_can_be_removed() {
    let fx = Fixture::new(0);
    install_slack(&fx);
    let stored = polvo::types::StoredExtensionConnection {
        settings_json: "{}".to_string(),
        encrypted_credentials: "v1:not-of-this-install".to_string(),
        connected: true,
        webhook_checked_at: None,
        webhook_refused_at: None,
    };
    let slack_id = "slack".parse().unwrap();
    let saved = fx
        .storage
        .change_extension_connection(&fx.space_id, &slack_id, |_| anyhow::Ok(stored));
    saved.unwrap();

    let slack = &list(&fx).await[0];
    assert_eq!(slack["state"], "connected");
    // Nothing can be saved over it, so there is nothing to fill in.
    assert_eq!(slack["title"], "Slack");
    assert_eq!(slack["credentials"], json!([]));
    assert_eq!(slack["settings"], json!([]));
    assert_eq!(slack["actions"][0]["name"], "slack.post");
    assert!(
        slack["error"]
            .as_str()
            .unwrap()
            .contains("Remove the connection")
    );
    let body = json!({ "credentials": { "bot_token": TOKEN } });
    let answer = refused(&fx, "PUT", "/slack", body).await;
    assert_eq!(
        answer,
        (StatusCode::BAD_REQUEST, "unreadable_connection".to_string())
    );
    let (status, _) = call(&fx, "DELETE", "/slack", None).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn a_setup_keeps_each_step_and_is_no_connection_until_the_space_connects() {
    let fx = Fixture::new(0);
    install_slack(&fx);
    let slack_id = "slack".parse().unwrap();
    let address = || fx.storage.webhook_token(&fx.space_id, &slack_id).unwrap();
    let data_dir = &fx.services.data_dir;
    let usable = || {
        let (storage, secrets) = (&fx.storage, &fx.services.secrets);
        let actions =
            polvo::extensions::connected_actions(storage, secrets, data_dir, &fx.space_id);
        let connected = storage.connected_extensions(&fx.space_id).unwrap();
        (actions.unwrap().len(), connected.len())
    };

    // The first step may have nothing to save: it gives the address.
    let (status, slack) = call(&fx, "PUT", "/slack/setup", Some(json!({}))).await;
    assert_eq!(status, StatusCode::OK, "{slack}");
    assert_eq!(slack["state"], "in_setup");
    assert!(slack.get("error").is_none(), "{slack}");
    let token = address().unwrap();

    let body = json!({ "settings": { "channel": "C1" } });
    let (status, _) = call(&fx, "PUT", "/slack/setup", Some(body)).await;
    assert_eq!(status, StatusCode::OK);
    let slack = &list(&fx).await[0];
    assert_eq!(slack["state"], "in_setup");
    assert_eq!(slack["settings"][0]["value"], "C1");
    let unknown = json!({ "settings": { "team": "T1" } });
    let answer = refused(&fx, "PUT", "/slack/setup", unknown).await;
    assert_eq!(answer.1, "invalid_connection");
    let answer = refused(&fx, "PUT", "/slack", json!({})).await;
    assert_eq!(answer.1, "invalid_connection");

    // Also with every secret, only the owner's connect connects.
    let body = json!({ "credentials": { "bot_token": TOKEN } });
    let (_, slack) = call(&fx, "PUT", "/slack/setup", Some(body)).await;
    assert_eq!(slack["state"], "in_setup");
    assert_eq!(slack["credentials"][0]["set"], true);
    assert_eq!(usable(), (0, 0));

    let (status, slack) = call(&fx, "PUT", "/slack", Some(json!({}))).await;
    assert_eq!(status, StatusCode::OK, "{slack}");
    assert_eq!(slack["state"], "connected");
    assert_eq!(slack["settings"][0]["value"], "C1");
    assert_eq!(usable(), (1, 1));
    assert_eq!(address().unwrap(), token);

    // A step does not take a connection apart.
    let body = json!({ "credentials": { "bot_token": "" } });
    let answer = refused(&fx, "PUT", "/slack/setup", body).await;
    assert_eq!(answer.1, "invalid_connection");
    let (_, slack) = call(&fx, "PUT", "/slack/setup", Some(json!({}))).await;
    assert_eq!(slack["state"], "connected");
    let answer = refused(&fx, "PUT", "/polvo/setup", json!({})).await;
    assert_eq!(answer, (StatusCode::CONFLICT, "always_connected".into()));
}

#[tokio::test]
async fn a_setup_can_be_removed_also_when_the_folder_of_the_extension_is_gone() {
    let fx = Fixture::new(0);
    install_slack(&fx);
    let body = json!({ "credentials": { "bot_token": TOKEN } });
    let (status, _) = call(&fx, "PUT", "/slack/setup", Some(body)).await;
    assert_eq!(status, StatusCode::OK);
    std::fs::remove_dir_all(fx.services.data_dir.join("extensions/slack")).unwrap();
    let slack = &list(&fx).await[0];
    assert_eq!(slack["state"], "in_setup");
    assert!(slack["error"].is_string());

    let (status, _) = call(&fx, "DELETE", "/slack", None).await;
    assert_eq!(status, StatusCode::OK);
    let slack_id = "slack".parse().unwrap();
    let stored = fx.storage.extension_connection(&fx.space_id, &slack_id);
    assert!(stored.unwrap().is_none());
    let token = fx.storage.webhook_token(&fx.space_id, &slack_id);
    assert!(token.unwrap().is_none());
}

#[tokio::test]
async fn a_mistake_in_the_setup_is_shown_and_stops_nothing_else() {
    let fx = Fixture::new(0);
    let install_with = |setup: &str| {
        let manifest = format!(
            "api: 0
title: Demo
credentials: [{{ key: token, label: Token, prefix: demo- }}]
actions: {{ post: {{ description: Post a message, run: [python3, post.py] }} }}
{setup}"
        );
        install(&fx, "demo", &manifest);
    };
    install_with("setup: { connect: [{ title: A key, text: Paste it., fields: [token] }] }");
    let demo = list(&fx).await[0].clone();
    assert_eq!(demo["credentials"][0]["prefix"], "demo-");
    assert_eq!(
        demo["setup"],
        json!({
            "connect": [{ "title": "A key", "text": "Paste it.", "fields": ["token"], "address_check": false }],
            "try": [],
        })
    );
    assert!(demo.get("setup_error").is_none());

    install_with("setup: { connect: [{ title: A key, text: Paste it., fields: [password] }] }");
    // The prefix is for the page: a service may change how its keys start.
    let body = json!({ "credentials": { "token": "another" } });
    let (status, demo) = call(&fx, "PUT", "/demo", Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{demo}");
    assert_eq!(demo["state"], "connected");
    assert!(demo.get("setup").is_none() && demo.get("error").is_none());
    let why = demo["setup_error"].as_str().unwrap();
    assert!(why.contains("`password`"), "{why}");
    let (storage, secrets) = (&fx.storage, &fx.services.secrets);
    let data_dir = &fx.services.data_dir;
    let actions = polvo::extensions::connected_actions(storage, secrets, data_dir, &fx.space_id);
    assert_eq!(actions.unwrap()[0].name.to_string(), "demo.post");
}

/// A change reads what is saved and writes it back with what was sent. A removal that came
/// between the two would be undone, and the secret would be back.
#[tokio::test]
async fn a_removal_waits_for_a_change_that_has_read_and_is_not_undone_by_it() {
    let fx = Fixture::new(0);
    install_slack(&fx);
    let body = json!({ "credentials": { "bot_token": TOKEN } });
    let (status, _) = call(&fx, "PUT", "/slack", Some(body)).await;
    assert_eq!(status, StatusCode::OK);
    let slack_id: polvo::types::ExtensionId = "slack".parse().unwrap();

    let mut removal = None;
    let changed = fx
        .storage
        .change_extension_connection(&fx.space_id, &slack_id, |before| {
            // The change has read the row. Now the owner removes the connection.
            let (storage, space_id, id) =
                (fx.storage.clone(), fx.space_id.clone(), slack_id.clone());
            let removing =
                std::thread::spawn(move || storage.delete_extension_connection(&space_id, &id));
            std::thread::sleep(std::time::Duration::from_millis(300));
            assert!(!removing.is_finished(), "the removal did not wait");
            removal = Some(removing);
            anyhow::Ok(before.unwrap())
        });
    changed.unwrap();
    assert!(removal.unwrap().join().unwrap().unwrap());
    let stored = fx.storage.extension_connection(&fx.space_id, &slack_id);
    assert!(stored.unwrap().is_none(), "the secret is back");
    assert_eq!(list(&fx).await[0]["state"], "not_connected");
}

/// Each sets another setting, at the same time. Without one lock around the read and the
/// write, one of them writes back the old value of the other.
#[tokio::test(flavor = "multi_thread")]
async fn two_changes_at_once_both_stay() {
    let fx = Fixture::new(0);
    let manifest = "api: 0
title: Slack
credentials: [{ key: bot_token, label: Bot token }]
settings: [{ key: channel, label: Channel }, { key: name, label: Name }]
";
    install(&fx, "slack", manifest);
    let body = json!({ "credentials": { "bot_token": TOKEN } });
    let (status, _) = call(&fx, "PUT", "/slack", Some(body)).await;
    assert_eq!(status, StatusCode::OK);

    for round in 0..40 {
        let value = format!("v{round}");
        let set = |key: &str| {
            call(
                &fx,
                "PUT",
                "/slack",
                Some(json!({ "settings": { key: value } })),
            )
        };
        let ((first, _), (second, _)) = tokio::join!(set("channel"), set("name"));
        assert_eq!((first, second), (StatusCode::OK, StatusCode::OK));
        let settings = &list(&fx).await[0]["settings"];
        assert_eq!(
            (&settings[0]["value"], &settings[1]["value"]),
            (&json!(value), &json!(value)),
            "round {round}"
        );
    }
}

/// The Slack that comes with Polvo: who only posts gives the bot token and nothing else.
#[tokio::test]
async fn slack_connects_and_can_post_without_the_signing_secret() {
    let fx = Fixture::new(0);
    let data_dir = &fx.services.data_dir;
    polvo::extensions::write_built_in(data_dir).unwrap();

    let secret = json!({ "credentials": { "signing_secret": "made-up" } });
    let (status, answer) = call(&fx, "PUT", "/slack", Some(secret)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(answer["error"]["message"], "Bot token is needed");

    let body = json!({ "credentials": { "bot_token": TOKEN } });
    let (status, answer) = call(&fx, "PUT", "/slack", Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let listed = list(&fx).await;
    let mut listed = listed.as_array().unwrap().iter();
    let slack = listed.find(|listed| listed["id"] == "slack").unwrap();
    assert_eq!(slack["state"], "connected");
    assert!(slack.get("error").is_none(), "{slack}");
    let fields = slack["credentials"].as_array().unwrap().iter();
    let fields: Vec<_> = fields
        .map(|field| (&field["key"], &field["set"], &field["optional"]))
        .collect();
    assert_eq!(
        fields,
        [
            (&json!("bot_token"), &json!(true), &json!(false)),
            (&json!("signing_secret"), &json!(false), &json!(true)),
        ]
    );

    // What an agent and a workflow ask before they run it.
    let (storage, secrets) = (&fx.storage, &fx.services.secrets);
    let actions =
        polvo::extensions::connected_actions(storage, secrets, data_dir, &fx.space_id).unwrap();
    assert_eq!(actions[0].name.to_string(), "slack.post");
    let name = "slack.post".parse().unwrap();
    let connection =
        polvo::extensions::connection_for(storage, secrets, data_dir, &fx.space_id, &name);
    assert_eq!(connection.unwrap().credentials["bot_token"], TOKEN);
}

#[tokio::test]
async fn a_manifest_that_gains_a_credential_says_what_is_needed_until_it_is_given() {
    let fx = Fixture::new(0);
    install_slack(&fx);
    let body = json!({ "credentials": { "bot_token": TOKEN } });
    let (status, answer) = call(&fx, "PUT", "/slack", Some(body)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(answer.get("error").is_none(), "{answer}");

    let manifest = "api: 0
title: Slack
credentials:
  - { key: bot_token, label: Bot token }
  - { key: signing_secret, label: Signing secret }
actions:
  post: { description: Post a message, run: [python3, actions/post.py] }
";
    install(&fx, "slack", manifest);
    let slack = &list(&fx).await[0];
    assert_eq!(slack["state"], "connected");
    assert_eq!(slack["error"], "Signing secret is needed");
    assert_eq!(slack["credentials"][0]["set"], true);
    assert_eq!(slack["credentials"][1]["set"], false);

    // No action runs for such a connection, and it says the same.
    let saved = polvo::extensions::saved_connection(
        &fx.storage,
        &fx.services.secrets,
        &fx.space_id,
        &"slack".parse().unwrap(),
    );
    let call_of_the_space = polvo::extensions::ActionCall {
        credentials: saved.unwrap().unwrap().credentials,
        ..Default::default()
    };
    let name = "slack.post".parse().unwrap();
    let ran = polvo::extensions::run_action(
        &fx.services.data_dir,
        false,
        &name,
        &call_of_the_space,
        || Ok(()),
        std::future::pending(),
    );
    assert_eq!(
        ran.await.unwrap_err().to_string(),
        "Signing secret is needed for the extension slack. The owner gives it in the settings"
    );

    // A change of something else is refused with the same words, and the secret repairs it.
    let (status, answer) = call(&fx, "PUT", "/slack", Some(json!({}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(answer["error"]["message"], "Signing secret is needed");
    let body = json!({ "credentials": { "signing_secret": "made-up" } });
    let (status, answer) = call(&fx, "PUT", "/slack", Some(body)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(answer.get("error").is_none(), "{answer}");
}

/// A failed read is Polvo's failure, not a connection to remove and make again.
#[tokio::test]
async fn a_database_that_cannot_be_read_is_an_internal_error() {
    let fx = Fixture::new(0);
    install_slack(&fx);
    let db = rusqlite::Connection::open(fx.services.data_dir.join("polvo.sqlite3")).unwrap();
    db.execute_batch("ALTER TABLE extension_connections RENAME COLUMN settings_json TO lost")
        .unwrap();

    let body = json!({ "credentials": { "bot_token": TOKEN } });
    let answer = refused(&fx, "PUT", "/slack", body).await;
    assert_eq!(
        answer,
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal_error".to_string()
        )
    );
    let (status, _) = call(&fx, "GET", "", None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn a_connection_whose_extension_is_gone_is_listed_and_can_be_removed() {
    let fx = Fixture::new(0);
    install_slack(&fx);
    install(&fx, "zulip", "api: 0\ntitle: Zulip");
    let body = json!({ "credentials": { "bot_token": TOKEN } });
    let (status, answer) = call(&fx, "PUT", "/slack", Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let extensions = fx.services.data_dir.join("extensions");
    std::fs::remove_dir_all(extensions.join("slack")).unwrap();

    // The secrets are still saved, so the owner sees the connection, in its place by id.
    assert_eq!(
        list(&fx).await,
        json!([
            {
                "id": "slack", "title": "slack", "state": "connected",
                "credentials": [], "settings": [], "actions": [], "events": [],
                "takes_webhooks": false, "has_schedules": false, "removable": true, "events_stuck": false,
                "error": "there is no extension slack",
            },
            {
                "id": "zulip", "title": "Zulip", "state": "not_connected",
                "credentials": [], "settings": [], "actions": [], "events": [],
                "takes_webhooks": false, "has_schedules": false, "removable": true, "events_stuck": false,
            },
        ])
    );
    let (status, _) = call(&fx, "DELETE", "/slack", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list(&fx).await.as_array().unwrap().len(), 1);
    let slack_id = "slack".parse().unwrap();
    let stored = fx.storage.extension_connection(&fx.space_id, &slack_id);
    assert!(stored.unwrap().is_none());
}

#[tokio::test]
async fn an_extension_behind_a_link_is_listed_with_the_reason_and_not_connected() {
    let fx = Fixture::new(0);
    let outside = fx.tmp.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("extension.yaml"), "api: 0\ntitle: Outside").unwrap();
    let extensions = fx.services.data_dir.join("extensions");
    std::fs::create_dir_all(&extensions).unwrap();
    std::os::unix::fs::symlink(&outside, extensions.join("linked")).unwrap();
    std::os::unix::fs::symlink(extensions.join("nowhere"), extensions.join("dangling")).unwrap();
    std::fs::write(extensions.join("notes"), "a file, not an extension").unwrap();

    let listed = list(&fx).await;
    let said: Vec<_> = listed
        .as_array()
        .unwrap()
        .iter()
        .map(|extension| (&extension["title"], &extension["error"]))
        .collect();
    let link = |id: &str| {
        json!(format!(
            "extension {id}: the folder is a link, and Polvo follows none in extensions/"
        ))
    };
    assert_eq!(
        said,
        [
            (&json!("dangling"), &link("dangling")),
            (&json!("linked"), &link("linked")),
        ]
    );
    let answer = refused(&fx, "PUT", "/linked", json!({})).await;
    assert_eq!(
        answer,
        (StatusCode::BAD_REQUEST, "invalid_extension".to_string())
    );
}

#[tokio::test]
async fn no_sandbox_of_an_agent_holds_an_extension_or_its_secrets() {
    let fx = Fixture::new(0);
    install_slack(&fx);
    let body = json!({ "credentials": { "bot_token": TOKEN } });
    let (status, answer) = call(&fx, "PUT", "/slack", Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{answer}");

    let request = TurnRequest {
        space_id: fx.space_id.clone(),
        agent_id: "polvo".into(),
        thread_id: fx.thread_id.clone(),
        run_id: "one".into(),
        text: "hello".to_string(),
        ..Default::default()
    };
    let turn = fx.live_runtime().prepare_turn(&request).await.unwrap();

    let extensions = fx.services.data_dir.join("extensions");
    let extensions = extensions.canonicalize().unwrap();
    assert!(!turn.env.sandbox.mounts.is_empty());
    for mount in &turn.env.sandbox.mounts {
        let host = mount
            .host_path
            .canonicalize()
            .unwrap_or(mount.host_path.clone());
        // Neither the folder, nor a part of it, nor a folder that holds it.
        assert!(!host.starts_with(&extensions), "{}", host.display());
        assert!(!extensions.starts_with(&host), "{}", host.display());
    }
    assert!(!turn.system_prompt.contains(TOKEN));
    assert!(!format!("{:?}", turn.env).contains(TOKEN));
}
