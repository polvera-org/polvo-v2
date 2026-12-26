//! A computer joins the hub with a one-time code.

mod support;

use std::path::Path;
use std::time::Duration;

use axum::response::Redirect;
use polvo::auth::sha256_hex;
use reqwest::{Client, Method, StatusCode};
use serde_json::{Value, json};
use support::Fixture;
use support::hub::{Hub, RunningArm, arm_command, polvo_arm, refusal};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::time::timeout;

/// Longer than the wait after one wrong try.
const AFTER_ONE_WRONG_TRY: Duration = Duration::from_millis(300);

#[tokio::test]
async fn a_computer_joins_with_a_code_and_then_needs_none() {
    let hub = Hub::start().await;
    let computer = TempDir::new().unwrap();
    let folder = computer.path().join("arm");
    let code = hub.make_code().await;
    assert_eq!(hub.arms().await, Vec::<Value>::new());

    let args = ["--hub", &hub.url, "--code", &code, "--name", "Studio"];
    let joined = RunningArm::start(&mut arm_command(&folder, &args)).await;
    assert!(joined.said.contains(&hub.url), "{}", joined.said);

    let arms = hub.arms().await;
    assert_eq!(arms.len(), 1);
    assert_eq!(arms[0]["name"], "Studio");
    let joined_at = arms[0]["joined_at"].as_str().unwrap();
    assert!(chrono::DateTime::parse_from_rfc3339(joined_at).is_ok());

    // The arm keeps the hub's address and its token, and nothing of a Polvo that serves.
    let own = folder.join("polvo-arm");
    let files: Vec<_> = std::fs::read_dir(&own)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(files, ["hub.json"]);
    let saved = std::fs::read_to_string(own.join("hub.json")).unwrap();
    let saved: Value = serde_json::from_str(&saved).unwrap();
    let token = saved["token"].as_str().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&own.join("hub.json")), 0o600);
        assert_eq!(mode(&own), 0o700);
        assert_eq!(mode(&folder), 0o700);
    }

    // The hub has only the hash, and nobody prints the token.
    assert!(hub.files_hold(&sha256_hex(token)));
    assert!(!hub.files_hold(token));
    assert!(!hub.files_hold(&code));
    assert!(!joined.said.contains(token));

    let again = RunningArm::start(&mut arm_command(&folder, &[])).await;
    assert!(again.said.contains(&hub.url), "{}", again.said);
    assert_eq!(hub.arms().await.len(), 1);
}

#[tokio::test]
async fn an_arm_is_named_after_its_computer_and_a_name_that_is_refused_keeps_the_code() {
    let hub = Hub::start().await;
    let computer = TempDir::new().unwrap();
    let code = hub.make_code().await;

    let args = ["--hub", &hub.url, "--code", &code, "--name", " "];
    let refused = refusal(&polvo_arm(computer.path(), &args).await);
    assert!(refused.contains("name"), "{refused}");

    hub.join(computer.path(), &code).await;
    let host = Command::new("uname").arg("-n").output().await.unwrap();
    let host = String::from_utf8(host.stdout).unwrap();
    let name = hub.arms().await[0]["name"].as_str().unwrap().to_string();
    assert!(!name.is_empty() && host.starts_with(&name), "{name} {host}");
}

#[tokio::test]
async fn an_arm_refuses_a_name_over_the_hubs_limit_before_it_dials() {
    let computer = TempDir::new().unwrap();
    let folder = computer.path().join("arm");
    // No hub is there.
    let long = "n".repeat(2000);
    let args = [
        "--hub",
        "http://127.0.0.1:1",
        "--code",
        "0000",
        "--name",
        &long,
    ];
    let said = refusal(&polvo_arm(&folder, &args).await);
    assert!(said.contains("at most 80 characters"), "{said}");
    assert!(!folder.exists());

    // The limit counts what the hub keeps: the name without the spaces around it.
    let hub = Hub::start().await;
    let code = hub.make_code().await;
    let longest = "é".repeat(80);
    let padded = format!("{longest}{}", " ".repeat(2000));
    let args = ["--hub", &hub.url, "--code", &code, "--name", &padded];
    RunningArm::start(&mut arm_command(&folder, &args)).await;
    assert_eq!(hub.arms().await[0]["name"], longest.as_str());
}

#[tokio::test]
async fn the_list_of_arms_has_the_public_address_of_the_hub_when_it_has_one() {
    let hub = Hub::start().await;
    let (_, body) = hub.owner(Method::GET, "/arms").await;
    assert_eq!(body.get("public_url"), None);

    // As `polvo arm` keeps the address it joins: an origin, without a slash or the port of https.
    let hub = Hub::start_behind(Some("https://Polvo.example.com:443/")).await;
    let (_, body) = hub.owner(Method::GET, "/arms").await;
    assert_eq!(body["public_url"], "https://polvo.example.com");
}

#[tokio::test]
async fn a_wrong_a_used_and_an_expired_code_each_say_so() {
    let hub = Hub::start().await;
    let first = TempDir::new().unwrap();
    let second = TempDir::new().unwrap();
    let code = hub.make_code().await;
    let old = hub.make_code().await;

    let wrong = hub.join_refused(second.path(), "0000-0000-0000").await;
    assert!(wrong.contains("does not know this code"), "{wrong}");
    tokio::time::sleep(AFTER_ONE_WRONG_TRY).await;

    hub.join(first.path(), &code).await;
    let used = hub.join_refused(second.path(), &code).await;
    assert!(used.contains("was used"), "{used}");
    tokio::time::sleep(AFTER_ONE_WRONG_TRY).await;

    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(10 * 60)).await;
    tokio::time::resume();
    let expired = hub.join_refused(second.path(), &old).await;
    assert!(expired.contains("expired"), "{expired}");

    assert_eq!(hub.arms().await.len(), 1);
    assert!(!second.path().join("polvo-arm/hub.json").exists());
}

#[tokio::test]
async fn a_refused_code_makes_the_next_try_wait_also_when_it_was_right_once() {
    let hub = Hub::start().await;
    let computer = TempDir::new().unwrap();
    let (used, code) = (hub.make_code().await, hub.make_code().await);
    let join = |code: &str| {
        let body = json!({ "code": code, "name": "Studio" });
        let request = Client::new().post(format!("{}/api/v1/arms/join", hub.url));
        async move { request.json(&body).send().await.unwrap().status() }
    };
    hub.join(computer.path(), &used).await;

    assert_eq!(join("wrong").await, StatusCode::UNAUTHORIZED);
    assert_eq!(join(&code).await, StatusCode::TOO_MANY_REQUESTS);
    tokio::time::sleep(AFTER_ONE_WRONG_TRY).await;
    // A used code does not start the count again: this is the second wrong try, so 500 ms.
    assert_eq!(join(&used).await, StatusCode::UNAUTHORIZED);
    tokio::time::sleep(AFTER_ONE_WRONG_TRY).await;
    assert_eq!(join(&code).await, StatusCode::TOO_MANY_REQUESTS);
    tokio::time::sleep(AFTER_ONE_WRONG_TRY).await;
    assert_eq!(join(&code).await, StatusCode::OK);
}

#[tokio::test]
async fn a_removed_arm_is_gone_with_its_hash() {
    let hub = Hub::start().await;
    let computer = TempDir::new().unwrap();
    hub.arm(computer.path()).await;
    let arm = format!("/arms/{}", hub.arms().await[0]["id"].as_str().unwrap());

    assert_eq!(
        hub.owner(Method::DELETE, &arm).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(hub.arms().await, Vec::<Value>::new());
    let (status, body) = hub.owner(Method::DELETE, &arm).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "arm_not_found");
}

#[tokio::test]
async fn only_the_owner_makes_codes_and_sees_or_removes_arms() {
    let fx = Fixture::new(0);
    for (method, uri) in [
        ("POST", "/api/v1/arms/codes"),
        ("GET", "/api/v1/arms"),
        ("DELETE", "/api/v1/arms/any"),
    ] {
        let request = http::Request::builder()
            .method(method)
            .uri(uri)
            .header(http::header::HOST, "127.0.0.1:4141")
            .body(axum::body::Body::empty())
            .unwrap();
        let answer = tower::ServiceExt::oneshot(fx.app.clone(), request);
        assert_eq!(answer.await.unwrap().status(), 401, "{method} {uri}");
    }
}

#[tokio::test]
async fn a_hub_with_plain_http_on_the_network_is_refused_before_anything_is_sent() {
    let computer = TempDir::new().unwrap();
    let folder = computer.path().join("arm");
    let args = ["--hub", "http://polvo.example.com", "--code", "0000"];
    let said = refusal(&polvo_arm(&folder, &args).await);
    assert!(said.contains("use https://"), "{said}");
    assert!(!folder.exists());
}

#[tokio::test]
async fn a_code_typed_in_lower_case_with_spaces_around_it_joins() {
    let hub = Hub::start().await;
    let computer = TempDir::new().unwrap();
    // A code of digits only has no lower case, and is too rare to matter here.
    let typed = format!("  {} ", hub.make_code().await.to_lowercase());
    hub.join(computer.path(), &typed).await;
}

#[tokio::test]
async fn a_join_reads_a_body_of_at_most_1_kib() {
    let hub = Hub::start().await;
    let join = |body: String| {
        let request = Client::new().post(format!("{}/api/v1/arms/join", hub.url));
        let request = request.header("content-type", "application/json");
        async move { request.body(body).send().await.unwrap().status() }
    };
    let body = json!({ "code": hub.make_code().await, "name": "Studio" }).to_string();
    let too_long = format!("{body:<1025}");
    assert_eq!(join(too_long).await, StatusCode::PAYLOAD_TOO_LARGE);

    // The longest name, as a client writes it that escapes all but ASCII.
    let longest = body.replace("Studio", &"\\ud83d\\udc19".repeat(80));
    assert_eq!(join(longest).await, StatusCode::OK);
}

#[cfg(unix)]
#[tokio::test]
async fn a_folder_that_holds_other_things_keeps_its_mode() {
    use std::os::unix::fs::PermissionsExt;
    let hub = Hub::start().await;
    let shared = TempDir::new().unwrap();
    std::fs::set_permissions(shared.path(), PermissionsExt::from_mode(0o755)).unwrap();
    hub.arm(shared.path()).await;
    let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(shared.path()), 0o755);
    assert_eq!(mode(&shared.path().join("polvo-arm")), 0o700);
}

#[tokio::test]
async fn a_new_password_ends_the_codes() {
    let hub = Hub::start().await;
    let computer = TempDir::new().unwrap();
    let code = hub.make_code().await;
    let change = Client::new()
        .post(format!("{}/api/v1/auth/password", hub.url))
        .bearer_auth(&hub.install_key)
        .json(&json!({ "current_password": "correct horse", "new_password": "battery staple" }));
    assert_eq!(
        change.send().await.unwrap().status(),
        StatusCode::NO_CONTENT
    );

    let refused = hub.join_refused(computer.path(), &code).await;
    assert!(refused.contains("does not know this code"), "{refused}");
}

#[tokio::test]
async fn a_code_does_not_follow_a_redirect() {
    let hub = Hub::start().await;
    let computer = TempDir::new().unwrap();
    let code = hub.make_code().await;
    // 308 repeats the request with its body, so a client that follows it joins the hub.
    let target = format!("{}/api/v1/arms/join", hub.url);
    let elsewhere = axum::Router::new().fallback(async move || Redirect::permanent(&target));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, elsewhere).await.unwrap() });

    let args = ["--hub", &url, "--code", &code];
    let refused = refusal(&polvo_arm(computer.path(), &args).await);
    assert!(refused.contains("308"), "{refused}");
    assert_eq!(hub.arms().await, Vec::<Value>::new());
    assert!(!computer.path().join("polvo-arm/hub.json").exists());
}

/// A hub that gives this token to every computer that joins.
async fn hub_that_gives(token: &str) -> String {
    let joined = json!({ "v": 1, "token": token });
    let hub = axum::Router::new().fallback(async move || axum::Json(joined));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, hub).await.unwrap() });
    url
}

#[tokio::test]
async fn a_computer_joins_only_with_a_plain_token() {
    let computer = TempDir::new().unwrap();
    let file = computer.path().join("polvo-arm/hub.json");
    let longest = "x".repeat(256);
    for token in [
        "",
        "secret\nname=value",
        "secret\r",
        "secret\0",
        "sec ret",
        "s\u{e9}cret",
        &format!("{longest}x"),
    ] {
        let url = hub_that_gives(token).await;
        let mut command = arm_command(computer.path(), &["--hub", &url, "--code", "0000"]);
        // An arm that joined does not stop.
        let output = timeout(Duration::from_secs(20), command.kill_on_drop(true).output());
        let output = output
            .await
            .unwrap_or_else(|_| panic!("joined with {token:?}"));
        let said = refusal(&output.unwrap());
        assert!(said.contains("did not join"), "{said}");
        assert_eq!(said.trim_end().lines().count(), 1, "{said}");
        assert!(!said.contains("cret"), "{said}");
        assert!(!file.exists(), "{token:?}");
    }

    let url = hub_that_gives(&longest).await;
    let args = ["--hub", &url, "--code", "0000"];
    RunningArm::start_until(&mut arm_command(computer.path(), &args), "Joined").await;
    assert!(std::fs::read_to_string(file).unwrap().contains(&longest));
}

#[tokio::test]
async fn a_proxy_never_reads_the_code() {
    let hub = Hub::start().await;
    let computer = TempDir::new().unwrap();
    let code = hub.make_code().await;
    let proxy = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", proxy.local_addr().unwrap());
    let join = |hub: &str| {
        let mut command = arm_command(computer.path(), &["--hub", hub, "--code", &code]);
        for name in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
            command
                .env(name, &address)
                .env(name.to_lowercase(), &address);
        }
        command.env_remove("NO_PROXY").env_remove("no_proxy");
        command
    };

    // A hub elsewhere: the proxy is asked for a tunnel, and what goes through it is encrypted.
    let tunnel = async {
        let (mut client, _) = proxy.accept().await.unwrap();
        let mut got = vec![0; 4096];
        let asked = client.read(&mut got).await.unwrap();
        client.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.unwrap();
        let hello = client.read(&mut got[asked..]).await.unwrap();
        got.truncate(asked + hello);
        (got, hello)
    };
    let mut elsewhere = join("https://polvo.example.com");
    let (output, (got, hello)) = tokio::join!(elsewhere.output(), tunnel);
    refusal(&output.unwrap());
    assert!(got.starts_with(b"CONNECT polvo.example.com:443 "));
    assert!(hello > 0);
    assert!(!String::from_utf8_lossy(&got).contains(&code));

    // A hub on this computer: the proxy is not used.
    RunningArm::start(&mut join(&hub.url)).await;
    assert_eq!(hub.arms().await.len(), 1);
}

#[tokio::test]
async fn an_arm_without_a_hub_says_how_to_join_one() {
    let computer = TempDir::new().unwrap();
    let folder = computer.path().join("arm");
    let said = refusal(&polvo_arm(&folder, &[]).await);
    assert!(said.contains("polvo arm --hub"), "{said}");
    assert!(!folder.exists());
}
