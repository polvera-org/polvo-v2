//! A computer joins the hub with a one-time code: a real hub on a socket, and `polvo arm` as the
//! owner starts it.

mod support;

use std::path::Path;
use std::process::Output;
use std::sync::Arc;
use std::time::Duration;

use axum::response::Redirect;
use polvo::auth::{AuthService, sha256_hex};
use polvo::http::{AppState, build_router};
use polvo::runtime::ScriptedRuntime;
use polvo::runtime::crab::CrabRuntimeServices;
use reqwest::{Client, Method, StatusCode};
use serde_json::{Value, json};
use support::Fixture;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::process::Command;

/// Longer than the wait after one wrong try.
const AFTER_ONE_WRONG_TRY: Duration = Duration::from_millis(300);

struct Hub {
    data: TempDir,
    url: String,
    install_key: String,
}

impl Hub {
    async fn start() -> Self {
        let data = TempDir::new().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let auth = AuthService::initialize(data.path(), port, false).unwrap();
        auth.set_password("correct horse").unwrap();
        let install_key = auth.install_key().to_string();
        let services = CrabRuntimeServices::open(data.path().to_path_buf()).unwrap();
        let runtime = Arc::new(ScriptedRuntime::new(0));
        let app = build_router(AppState::new(auth, services, runtime, "scripted").unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            data,
            url: format!("http://127.0.0.1:{port}"),
            install_key,
        }
    }

    /// Sends a request as the owner.
    async fn owner(&self, method: Method, path: &str) -> (StatusCode, Value) {
        let request = Client::new()
            .request(method, format!("{}/api/v1{path}", self.url))
            .bearer_auth(&self.install_key);
        let response = request.send().await.unwrap();
        let status = response.status();
        (status, response.json().await.unwrap_or_default())
    }

    async fn make_code(&self) -> String {
        let (status, body) = self.owner(Method::POST, "/arms/codes").await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["code"].as_str().unwrap().to_string()
    }

    async fn arms(&self) -> Vec<Value> {
        let (status, body) = self.owner(Method::GET, "/arms").await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["arms"].as_array().unwrap().clone()
    }

    /// Everything in the hub's data folder, the database and its log included.
    fn files_hold(&self, text: &str) -> bool {
        std::fs::read_dir(self.data.path()).unwrap().any(|entry| {
            let bytes = std::fs::read(entry.unwrap().path()).unwrap_or_default();
            bytes
                .windows(text.len())
                .any(|part| part == text.as_bytes())
        })
    }

    async fn join(&self, folder: &Path, code: &str) -> Output {
        polvo_arm(folder, &["--hub", &self.url, "--code", code]).await
    }
}

async fn polvo_arm(folder: &Path, args: &[&str]) -> Output {
    arm_command(folder, args).output().await.unwrap()
}

fn arm_command(folder: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_polvo"));
    command.arg("arm").arg("--data-dir").arg(folder).args(args);
    command
}

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn refusal(output: &Output) -> String {
    assert!(!output.status.success(), "{output:?}");
    String::from_utf8_lossy(&output.stderr).to_string()
}

#[tokio::test]
async fn a_computer_joins_with_a_code_and_then_needs_none() {
    let hub = Hub::start().await;
    let computer = TempDir::new().unwrap();
    let folder = computer.path().join("arm");
    let code = hub.make_code().await;
    assert_eq!(hub.arms().await, Vec::<Value>::new());

    let args = ["--hub", &hub.url, "--code", &code, "--name", "Studio"];
    let joined = polvo_arm(&folder, &args).await;
    assert!(joined.status.success(), "{joined:?}");
    assert!(said(&joined).contains(&hub.url), "{joined:?}");

    let arms = hub.arms().await;
    assert_eq!(arms.len(), 1);
    assert_eq!(arms[0]["name"], "Studio");
    assert_eq!(arms[0]["state"], "offline");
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
    assert!(!format!("{joined:?}").contains(token));

    let again = polvo_arm(&folder, &[]).await;
    assert!(again.status.success(), "{again:?}");
    assert!(said(&again).contains(&hub.url), "{again:?}");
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

    assert!(hub.join(computer.path(), &code).await.status.success());
    let host = Command::new("uname").arg("-n").output().await.unwrap();
    let host = String::from_utf8(host.stdout).unwrap();
    let name = hub.arms().await[0]["name"].as_str().unwrap().to_string();
    assert!(!name.is_empty() && host.starts_with(&name), "{name} {host}");
}

#[tokio::test]
async fn a_wrong_a_used_and_an_expired_code_each_say_so() {
    let hub = Hub::start().await;
    let first = TempDir::new().unwrap();
    let second = TempDir::new().unwrap();
    let code = hub.make_code().await;
    let old = hub.make_code().await;

    let wrong = refusal(&hub.join(second.path(), "0000-0000-0000").await);
    assert!(wrong.contains("does not know this code"), "{wrong}");
    tokio::time::sleep(AFTER_ONE_WRONG_TRY).await;

    assert!(hub.join(first.path(), &code).await.status.success());
    let used = refusal(&hub.join(second.path(), &code).await);
    assert!(used.contains("was used"), "{used}");
    tokio::time::sleep(AFTER_ONE_WRONG_TRY).await;

    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(10 * 60)).await;
    tokio::time::resume();
    let expired = refusal(&hub.join(second.path(), &old).await);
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
    assert!(hub.join(computer.path(), &used).await.status.success());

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
    let code = hub.make_code().await;
    assert!(hub.join(computer.path(), &code).await.status.success());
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
    let joined = hub.join(computer.path(), &typed).await;
    assert!(joined.status.success(), "{joined:?}");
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
    let code = hub.make_code().await;
    assert!(hub.join(shared.path(), &code).await.status.success());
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

    let refused = refusal(&hub.join(computer.path(), &code).await);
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
    let joined = join(&hub.url).output().await.unwrap();
    assert!(joined.status.success(), "{joined:?}");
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
