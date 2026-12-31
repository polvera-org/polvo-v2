//! The connection that an arm keeps open to its hub.

mod support;

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use anyhow::bail;
use axum::Router;
use axum::body::Body;
use axum::extract::WebSocketUpgrade;
use axum::routing::get;
use futures_util::{FutureExt, SinkExt, StreamExt};
use polvo::arms::{ConnectedArms, Goodbye, STOPPED_EXIT_CODE, VERSION, run_arm_as};
use polvo::config::ArmConfig;
use polvo::storage::Storage;
use polvo::types::{ArmId, ArmName, ArmState, SpaceId};
use reqwest::{Client, Method, Response, StatusCode, Upgraded, header};
use serde_json::{Value, json};
use support::hub::{Hub, RunningArm, Way, arm_command, pass, polvo_arm, refusal};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::timeout;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::Role;
use tower::ServiceExt;

/// The state of the only arm of the hub.
async fn state(hub: &Hub) -> String {
    let arms = hub.arms().await;
    assert_eq!(arms.len(), 1, "{arms:?}");
    arms[0]["state"].as_str().unwrap().to_string()
}

async fn becomes(hub: &Hub, wanted: &str) {
    for _ in 0..200 {
        if state(hub).await == wanted {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the arm did not become {wanted}");
}

async fn remove(hub: &Hub) {
    let id = hub.arms().await[0]["id"].as_str().unwrap().to_string();
    let (status, _) = hub.owner(Method::DELETE, &format!("/arms/{id}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// When the hub last heard from its only arm.
async fn last_seen(hub: &Hub) -> Option<String> {
    let seen = hub.arms().await[0]
        .get("last_seen_at")?
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        chrono::DateTime::parse_from_rfc3339(&seen).is_ok(),
        "{seen}"
    );
    Some(seen)
}

/// Asks for a connection as the program does.
async fn connect(hub: &str, token: Option<&str>) -> Response {
    connect_as(hub, token, Some(VERSION)).await
}

async fn connect_as(hub: &str, token: Option<&str>, version: Option<&str>) -> Response {
    let mut request = Client::new()
        .get(format!("{hub}/api/v1/arms/connect"))
        .header(header::CONNECTION, "Upgrade")
        .header(header::UPGRADE, "websocket")
        .header(header::SEC_WEBSOCKET_VERSION, "13")
        .header(header::SEC_WEBSOCKET_KEY, "dGhlIHNhbXBsZSBub25jZQ==");
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    if let Some(version) = version {
        request = request.header("x-polvo-version", version);
    }
    request.send().await.unwrap()
}

/// A connection that sends only what the test sends.
async fn quiet_arm(hub: &str, token: &str) -> WebSocketStream<Upgraded> {
    let connection = connect(hub, Some(token)).await.upgrade().await.unwrap();
    WebSocketStream::from_raw_socket(connection, Role::Client, None).await
}

/// Joins through the way, with a new code.
async fn arm_through(way: &Way, hub: &Hub, folder: &Path) -> RunningArm {
    let code = hub.make_code().await;
    let args = ["--hub", &way.url, "--code", &code];
    RunningArm::start(&mut arm_command(folder, &args)).await
}

#[tokio::test]
async fn an_arm_is_online_while_its_program_runs_and_every_space_hears_of_it() {
    let hub = Hub::start().await;
    let computer = TempDir::new().unwrap();
    let spaces = [SpaceId::from("first"), SpaceId::from("second")];
    let mut pages = spaces
        .each_ref()
        .map(|space| hub.storage.event_streams.subscribe(space));

    let mut arm = hub.arm(computer.path()).await;
    becomes(&hub, "online").await;
    assert!(last_seen(&hub).await.is_some());
    // SIGKILL: the program says no goodbye.
    arm.child.kill().await.unwrap();
    becomes(&hub, "offline").await;
    remove(&hub).await;

    // It joined, connected, went offline and was removed.
    for (space, page) in spaces.iter().zip(&mut pages) {
        for _ in 0..4 {
            let event = page.try_recv().unwrap();
            assert_eq!(event.kind, "arms.changed");
            assert_eq!(&event.space_id, space);
            assert_eq!(event.data, Value::Null);
        }
        assert!(page.try_recv().is_err());
    }
}

#[tokio::test]
async fn an_arm_that_says_nothing_for_half_a_minute_is_offline() {
    let hub = Hub::start().await;
    let token = hub.token().await;
    assert_eq!(state(&hub).await, "offline");
    assert_eq!(last_seen(&hub).await, None);

    let mut arm = quiet_arm(&hub.url, &token).await;
    becomes(&hub, "online").await;
    let connected = last_seen(&hub).await;
    pass(20).await;
    arm.send(Message::Ping(Default::default())).await.unwrap();
    pass(20).await;
    assert_eq!(state(&hub).await, "online");
    let pinged = last_seen(&hub).await;
    assert!(pinged > connected, "{connected:?} {pinged:?}");

    // The connection is still open on this side, as after a cut network.
    pass(11).await;
    assert_eq!(state(&hub).await, "offline");
    assert_eq!(last_seen(&hub).await, pinged);
}

#[tokio::test]
async fn removing_an_arm_ends_its_program_which_says_why() {
    let hub = Hub::start().await;
    let computer = TempDir::new().unwrap();
    let arm = hub.arm(computer.path()).await;
    remove(&hub).await;
    let said = arm.stopped().await;
    assert!(said.contains("The hub removed this arm"), "{said}");

    let again = polvo_arm(computer.path(), &[]).await;
    assert_eq!(again.status.code(), Some(STOPPED_EXIT_CODE));
    let again = refusal(&again);
    assert!(again.contains("does not know this arm"), "{again}");
    assert_eq!(hub.arms().await, Vec::<Value>::new());
}

/// What the hub lists of the workbenches of an arm that says this when it connects.
async fn listed_workbenches(said: Option<&[u8]>) -> Option<Value> {
    let hub = Hub::start().await;
    let token = hub.token().await;
    let mut request = Client::new()
        .get(format!("{}/api/v1/arms/connect", hub.url))
        .bearer_auth(token)
        .header(header::CONNECTION, "Upgrade")
        .header(header::UPGRADE, "websocket")
        .header(header::SEC_WEBSOCKET_VERSION, "13")
        .header(header::SEC_WEBSOCKET_KEY, "dGhlIHNhbXBsZSBub25jZQ==")
        .header("x-polvo-version", VERSION);
    if let Some(said) = said {
        request = request.header("x-polvo-workbenches", said);
    }
    let connection = request.send().await.unwrap().upgrade().await.unwrap();
    becomes(&hub, "online").await;
    let listed = hub.arms().await[0].get("workbenches").cloned();
    drop(connection);
    becomes(&hub, "offline").await;
    assert_eq!(hub.arms().await[0].get("workbenches"), None);
    listed
}

#[tokio::test]
async fn what_an_arm_says_of_its_workbenches_is_listed_while_it_is_online() {
    assert_eq!(
        listed_workbenches(Some(b"ready")).await,
        Some(json!("ready"))
    );
    let why = "Docker is not running: <a href=\"https://example.com\">voil\u{e0}</a>";
    let listed = listed_workbenches(Some(why.as_bytes())).await;
    assert_eq!(listed, Some(json!({ "missing": why })));
    // An arm that says nothing is listed as before.
    assert_eq!(listed_workbenches(None).await, None);
    assert_eq!(listed_workbenches(Some(b"")).await, None);
}

#[tokio::test]
async fn the_sentence_of_an_arm_is_cleaned_and_bounded() {
    let listed = listed_workbenches(Some("No.\t\u{9b}2J\u{85}Yes".as_bytes())).await;
    assert_eq!(listed, Some(json!({ "missing": "No.2JYes" })));
    let listed = listed_workbenches(Some("x".repeat(100_000).as_bytes())).await;
    assert_eq!(listed, Some(json!({ "missing": "x".repeat(500) })));
}

/// Connects an arm whose token the hub has checked, and runs `meanwhile` before the hub has the
/// connection. Returns the code with which the hub closed it.
async fn closed_after(meanwhile: fn(&Storage, &ConnectedArms, &ArmId)) -> u16 {
    let storage = Storage::open_in_memory().unwrap();
    let name = ArmName::try_from("Studio".to_string()).unwrap();
    storage.add_arm(&name, "old hash", None).unwrap();
    let arm = storage.arm_with_token("old hash").unwrap().unwrap();
    let arms = ConnectedArms::new(storage.clone());

    let open = arms.clone();
    let connect = async move |upgrade: WebSocketUpgrade| {
        upgrade.on_upgrade(async move |socket| {
            meanwhile(&storage, &open, &arm);
            open.hold(socket, arm, "old hash", None).await;
        })
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let app = Router::new().route("/api/v1/arms/connect", get(connect));
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let mut socket = quiet_arm(&url, "").await;
    let message = tokio::time::timeout(Duration::from_secs(5), socket.next()).await;
    let message = message.expect("the connection stays").unwrap().unwrap();
    assert!(
        arms.list()
            .unwrap()
            .iter()
            .all(|arm| arm.state == ArmState::Offline)
    );
    let Message::Close(Some(frame)) = message else {
        panic!("{message:?}");
    };
    frame.code.into()
}

#[tokio::test]
async fn an_arm_comes_back_by_itself_and_stops_for_good_when_it_was_removed() {
    let (mut way, hub) = Way::open().await;
    let computer = TempDir::new().unwrap();
    let mut arm = arm_through(&way, &hub, computer.path()).await;
    becomes(&hub, "online").await;

    way.cut().await;
    becomes(&hub, "offline").await;
    let said = arm.says().await;
    assert!(said.contains("Cannot reach the hub"), "{said}");
    // Long enough for more than one try, which says nothing more.
    tokio::time::sleep(Duration::from_secs(4)).await;
    way.restore().await;
    let said = arm.says().await;
    assert!(said.contains("Connected to the hub"), "{said}");
    becomes(&hub, "online").await;

    // Removed while it cannot hear of it: the answer to its next try stops it.
    way.cut().await;
    becomes(&hub, "offline").await;
    remove(&hub).await;
    way.restore().await;
    let output = arm.child.wait_with_output();
    let output = timeout(Duration::from_secs(20), output).await;
    let output = output.expect("the arm did not stop").unwrap();
    assert_eq!(output.status.code(), Some(STOPPED_EXIT_CODE));
    let said = refusal(&output);
    assert!(said.contains("does not know this arm"), "{said}");
}

#[tokio::test]
async fn a_401_that_is_not_the_hubs_is_tried_again() {
    // As a proxy with a password in front of the hub answers.
    let proxy = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", proxy.local_addr().unwrap());
    let computer = TempDir::new().unwrap();
    let folder = computer.path().join("polvo-arm");
    std::fs::create_dir(&folder).unwrap();
    let saved = json!({ "hub": url, "token": "secret" });
    std::fs::write(folder.join("hub.json"), saved.to_string()).unwrap();
    let mut command = arm_command(computer.path(), &[]);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut arm = command.kill_on_drop(true).spawn().unwrap();

    let other = r#"{"v":1,"error":{"code":"unauthorized","message":"No","retry":"never"}}"#;
    for body in ["", other] {
        let answer = format!(
            "HTTP/1.1 401 Unauthorized\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}",
            body.len()
        );
        let dial = timeout(Duration::from_secs(20), proxy.accept()).await;
        let (mut connection, _) = dial.expect("the arm did not dial").unwrap();
        assert!(connection.read(&mut [0; 4096]).await.unwrap() > 0);
        connection.write_all(answer.as_bytes()).await.unwrap();
    }
    let again = timeout(Duration::from_secs(20), proxy.accept()).await;
    again.expect("the arm did not dial again").unwrap();
    assert!(arm.try_wait().unwrap().is_none());
}

#[tokio::test]
async fn an_arm_whose_token_was_replaced_while_it_connected_does_not_stay() {
    let code = closed_after(|storage, arms, arm| {
        let name = ArmName::try_from("Studio".to_string()).unwrap();
        storage.add_arm(&name, "new hash", Some(arm)).unwrap();
        arms.end(arm, Goodbye::Replaced);
    });
    assert_eq!(code.await, 4002);
}

#[tokio::test]
async fn a_join_that_is_cut_still_ends_the_connection_on_the_old_token() {
    let hub = Hub::start().await;
    let old = hub.token().await;
    let _arm = quiet_arm(&hub.url, &old).await;
    becomes(&hub, "online").await;
    // The hub writes nothing more for the connection, so only the join waits for the lock below.
    while last_seen(&hub).await.is_none() {}
    let body = json!({ "code": hub.make_code().await, "name": "Studio" });
    let join = axum::http::Request::post("/api/v1/arms/join")
        .header(header::HOST, hub.url.trim_start_matches("http://"))
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, format!("Bearer {old}"))
        .body(Body::from(body.to_string()))
        .unwrap();

    // The save cannot end before the request is dropped.
    let database = rusqlite::Connection::open(hub.data.path().join("polvo.sqlite3")).unwrap();
    database.execute_batch("BEGIN IMMEDIATE").unwrap();
    let answer = hub.app.clone().oneshot(join).now_or_never();
    assert!(answer.is_none(), "{answer:?}");
    drop(database);

    let replaced =
        async { while connect(&hub.url, Some(&old)).await.status() != StatusCode::UNAUTHORIZED {} };
    let replaced = timeout(Duration::from_secs(10), replaced).await;
    replaced.expect("the new token was not saved");
    becomes(&hub, "offline").await;
}

#[tokio::test]
async fn an_arm_removed_while_it_connected_hears_that_it_was_removed() {
    let code = closed_after(|storage, arms, arm| {
        assert!(storage.delete_arm(arm).unwrap());
        arms.end(arm, Goodbye::Removed);
    });
    assert_eq!(code.await, 4001);
}

#[tokio::test]
async fn a_second_connection_of_an_arm_replaces_the_first() {
    let hub = Hub::start().await;
    let computer = TempDir::new().unwrap();
    let first = hub.arm(computer.path()).await;
    let second = RunningArm::start(&mut arm_command(computer.path(), &[])).await;
    let said = first.stopped().await;
    assert!(said.contains("took its place"), "{said}");
    assert_eq!(state(&hub).await, "online");
    drop(second);
    becomes(&hub, "offline").await;
}

#[tokio::test]
async fn a_computer_that_joins_again_keeps_its_place_in_the_list() {
    let hub = Hub::start().await;
    let computer = TempDir::new().unwrap();
    let first = hub.arm(computer.path()).await;
    let before = hub.arms().await;

    let code = hub.make_code().await;
    let args = ["--hub", &hub.url, "--code", &code, "--name", "New name"];
    let _second = RunningArm::start(&mut arm_command(computer.path(), &args)).await;
    assert!(first.stopped().await.contains("took its place"));
    let after = hub.arms().await;
    assert_eq!(after.len(), 1);
    assert_eq!(after[0]["id"], before[0]["id"]);
    assert_eq!(after[0]["name"], "New name");

    // Another computer with the same name is another arm.
    let other = TempDir::new().unwrap();
    let code = hub.make_code().await;
    let args = ["--hub", &hub.url, "--code", &code, "--name", "New name"];
    RunningArm::start(&mut arm_command(other.path(), &args)).await;
    assert_eq!(hub.arms().await.len(), 2);
}

#[tokio::test]
async fn a_token_goes_only_to_the_hub_that_gave_it() {
    let hub = Hub::start().await;
    let computer = TempDir::new().unwrap();
    hub.arm(computer.path()).await;

    let other = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", other.local_addr().unwrap());
    let request = async {
        let (mut client, _) = other.accept().await.unwrap();
        let mut got = vec![0; 4096];
        let read = client.read(&mut got).await.unwrap();
        client
            .write_all(b"HTTP/1.1 500 No\r\ncontent-length: 0\r\n\r\n")
            .await
            .unwrap();
        String::from_utf8_lossy(&got[..read]).to_lowercase()
    };
    let args = ["--hub", &url, "--code", "0000"];
    let (output, request) = tokio::join!(polvo_arm(computer.path(), &args), request);
    refusal(&output);
    assert!(request.contains("/api/v1/arms/join"), "{request}");
    assert!(!request.contains("authorization"), "{request}");
}

#[tokio::test]
async fn nobody_connects_without_the_token_of_an_arm() {
    let hub = Hub::start().await;
    let token = hub.token().await;
    let almost = format!("{}x", &token[..token.len() - 1]);
    // The key of the owner is not the token of an arm.
    for wrong in [
        None,
        Some(""),
        Some(almost.as_str()),
        Some(&hub.install_key),
    ] {
        let refused = connect(&hub.url, wrong).await;
        assert_eq!(refused.status(), StatusCode::UNAUTHORIZED);
        let body: Value = refused.json().await.unwrap();
        assert_eq!(body["error"]["code"], "arm_unknown");
    }
    assert_eq!(state(&hub).await, "offline");

    // And the token of an arm is not a login.
    let list = Client::new().get(format!("{}/api/v1/arms", hub.url));
    let list = list.bearer_auth(&token).send().await.unwrap();
    assert_eq!(list.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_frame_over_1_kib_is_refused_before_it_arrives() {
    let hub = Hub::start().await;
    let token = hub.token().await;
    let mut arm = connect(&hub.url, Some(&token))
        .await
        .upgrade()
        .await
        .unwrap();
    becomes(&hub, "online").await;
    // Only the start of a masked binary frame, which says that 1025 bytes follow.
    arm.write_all(&[0x82, 0xfe, 0x04, 0x01, 0, 0, 0, 0])
        .await
        .unwrap();
    becomes(&hub, "offline").await;
}

#[tokio::test]
async fn an_arm_of_another_version_needs_an_update_until_it_has_the_right_one() {
    let hub = Hub::start().await;
    let computer = TempDir::new().unwrap();
    let mut arm = hub.arm(computer.path()).await;
    arm.child.kill().await.unwrap();
    becomes(&hub, "offline").await;
    let mut page = hub.storage.event_streams.subscribe(&SpaceId::from("first"));

    let config = ArmConfig {
        command: None,
        hub: None,
        code: None,
        name: None,
        data_dir: Some(computer.path().to_path_buf()),
    };
    let outdated = tokio::spawn(run_arm_as(config, "0.0.1", |_| bail!("not in this test")));
    becomes(&hub, "needs_update").await;
    // It runs without its service, so it offers no update by itself.
    assert_eq!(
        hub.arms().await[0]["update"],
        json!({ "arm_version": "0.0.1", "hub_version": VERSION })
    );
    assert_eq!(page.try_recv().unwrap().kind, "arms.changed");
    // It does not give up: an update of the hub alone brings it back.
    assert!(!outdated.is_finished());
    outdated.abort();

    let _arm = RunningArm::start(&mut arm_command(computer.path(), &[])).await;
    becomes(&hub, "online").await;
    assert_eq!(hub.arms().await[0].get("update"), None);
    assert_eq!(page.try_recv().unwrap().kind, "arms.changed");
}

#[tokio::test]
async fn an_arm_newer_than_its_hub_is_told_to_update_the_older_one() {
    let hub = Hub::start().await;
    let token = hub.token().await;
    let refused = connect_as(&hub.url, Some(&token), Some("999.0.0")).await;
    let body: Value = refused.json().await.unwrap();
    assert_eq!(
        body["error"]["message"],
        format!(
            "This computer runs Polvo 999.0.0 and the hub runs Polvo {VERSION}. Update the older \
             one. After updating an arm, stop it and start it again."
        )
    );
}

/// Takes the next try of an arm and answers it, or hangs up when `answer` is empty.
async fn answer_a_try(hub: &TcpListener, answer: &str) {
    let dial = timeout(Duration::from_secs(70), hub.accept()).await;
    let (mut connection, _) = dial.expect("the arm did not dial").unwrap();
    assert!(connection.read(&mut [0; 4096]).await.unwrap() > 0);
    connection.write_all(answer.as_bytes()).await.unwrap();
}

/// It takes up to a minute: that long the arm waits after a refusal for its version.
#[tokio::test]
async fn a_refused_arm_says_when_the_hub_goes_away_and_when_it_is_back() {
    let hub = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = hub.local_addr().unwrap();
    let computer = TempDir::new().unwrap();
    let folder = computer.path().join("polvo-arm");
    std::fs::create_dir(&folder).unwrap();
    let saved = json!({ "hub": format!("http://{address}"), "token": "secret" });
    std::fs::write(folder.join("hub.json"), saved.to_string()).unwrap();
    let body = r#"{"v":1,"error":{"code":"arm_needs_update","message":"Update the older one.","retry":"after_change"}}"#;
    let refusal = format!(
        "HTTP/1.1 409 Conflict\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}",
        body.len()
    );

    let mut command = arm_command(computer.path(), &[]);
    let (mut arm, ()) = tokio::join!(
        RunningArm::start_until(&mut command, "Cannot reach the hub"),
        answer_a_try(&hub, "")
    );
    answer_a_try(&hub, &refusal).await;
    assert_eq!(arm.says().await, "Update the older one.");

    drop(hub);
    let said = arm.says().await;
    assert!(said.contains("Cannot reach the hub"), "{said}");
    // Long enough for another try, which says nothing more.
    tokio::time::sleep(Duration::from_secs(4)).await;
    let hub = TcpListener::bind(address).await.unwrap();
    answer_a_try(&hub, &refusal).await;
    assert_eq!(arm.says().await, "Update the older one.");
}

#[tokio::test]
async fn an_arm_that_names_no_version_is_refused_and_told_what_to_do() {
    let hub = Hub::start().await;
    let token = hub.token().await;
    let mut page = hub.storage.event_streams.subscribe(&SpaceId::from("first"));

    // An empty header and one too long to be a version name none either.
    let too_long = "1".repeat(33);
    for version in [None, Some(""), Some(too_long.as_str())] {
        let refused = connect_as(&hub.url, Some(&token), version).await;
        assert_eq!(refused.status(), StatusCode::CONFLICT);
        let body: Value = refused.json().await.unwrap();
        assert_eq!(body["error"]["code"], "arm_needs_update");
        let said = body["error"]["message"].as_str().unwrap();
        assert!(said.contains("an older Polvo"), "{said}");
        assert!(said.contains("Update the older one."), "{said}");
        assert_eq!(state(&hub).await, "needs_update");
        assert_eq!(
            hub.arms().await[0]["update"],
            json!({ "hub_version": VERSION })
        );
    }
    // Asking again is no news to the pages.
    assert_eq!(page.try_recv().unwrap().kind, "arms.changed");
    assert!(page.try_recv().is_err());
}

#[tokio::test]
async fn a_saved_hub_with_plain_http_on_the_network_gets_no_token() {
    let computer = TempDir::new().unwrap();
    let folder: &Path = &computer.path().join("polvo-arm");
    std::fs::create_dir(folder).unwrap();
    let saved = json!({ "hub": "http://polvo.example.com", "token": "secret" });
    std::fs::write(folder.join("hub.json"), saved.to_string()).unwrap();
    let said = refusal(&polvo_arm(computer.path(), &[]).await);
    assert!(said.contains("use https://"), "{said}");
}

#[tokio::test]
async fn an_arm_does_not_connect_with_a_saved_token_that_is_not_plain() {
    let hub = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", hub.local_addr().unwrap());
    let computer = TempDir::new().unwrap();
    let folder = computer.path().join("polvo-arm");
    std::fs::create_dir(&folder).unwrap();
    for token in ["secret\nname=value", &"secret".repeat(50)] {
        let saved = json!({ "hub": url, "token": token });
        std::fs::write(folder.join("hub.json"), saved.to_string()).unwrap();
        let mut command = arm_command(computer.path(), &[]);
        let output = command.kill_on_drop(true).output();
        let output = timeout(Duration::from_secs(20), output).await;
        let said = refusal(&output.expect("the arm goes on").unwrap());
        assert!(said.contains("is damaged. Join again"), "{said}");
        assert!(!said.contains("secret"), "{said}");
        assert!(hub.accept().now_or_never().is_none(), "the arm dialled");
    }
}
