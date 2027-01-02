//! The fixture that the test files share. Each file uses a part of it.
#![allow(dead_code)]

pub mod arms;
pub mod fake_github;
pub mod fake_slack;
pub mod hub;
pub mod liar;
pub mod programs;
pub mod space_git;

use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::{Body, BodyDataStream};
use axum::response::Response;
use futures_util::StreamExt;
use http::{Request, StatusCode, header};
use polvo::auth::AuthService;
use polvo::http::{AppState, build_router};
use polvo::runtime::crab::CrabRuntimeServices;
use polvo::runtime::{CrabRuntime, CrabRuntimeConfig, Runtime, ScriptedRuntime};
use polvo::spaces::agent_ids::load_with_agent_rows;
use polvo::spaces::create_agent::create_specialist_agent;
use polvo::spaces::schema::{bootstrap_space, load_and_validate_space};
use polvo::storage::{EnqueueSendResult, NewMessage, Storage, payload_hash};
use polvo::turns::Turns;
use polvo::types::{
    CreateAgentRequest, EventEnvelope, MessageRole, OutsideSource, SpaceId, ThreadId,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tokio::time::error::Elapsed;
use tower::ServiceExt;

async fn read(response: Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 2 * 1024 * 1024)
        .await
        .unwrap();
    let body =
        serde_json::from_slice(&bytes).unwrap_or_else(|_| String::from_utf8_lossy(&bytes).into());
    (status, body)
}

/// A server without spaces, in a temporary folder.
pub struct Server {
    pub tmp: TempDir,
    pub services: CrabRuntimeServices,
    pub storage: Storage,
    pub turns: Turns,
    pub event_received: Arc<tokio::sync::Notify>,
    pub app: axum::Router,
    pub bearer: String,
}

impl Server {
    pub fn new(delay_ms: u64) -> Self {
        Self::with_runtime(Arc::new(ScriptedRuntime::new(delay_ms)))
    }

    pub fn with_runtime(runtime: Arc<dyn Runtime>) -> Self {
        Self::start(runtime, false)
    }

    pub fn start(runtime: Arc<dyn Runtime>, dev: bool) -> Self {
        let tmp = TempDir::new().unwrap();
        let data_dir = tmp.path().join("data");
        let auth = AuthService::initialize(&data_dir, 4141, dev).unwrap();
        let bearer = auth.install_key().to_string();
        let services = CrabRuntimeServices::open(data_dir).unwrap();
        let state = AppState::new(auth, services.clone(), runtime, "scripted").unwrap();
        Self {
            tmp,
            storage: services.storage.clone(),
            services,
            turns: state.turns.clone(),
            event_received: state.turns.events_due.clone(),
            app: build_router(state),
            bearer,
        }
    }

    /// Sends a request as the owner. A body that is not JSON comes back as a string.
    pub async fn http(&self, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        let body = body.map_or(Body::empty(), |json| Body::from(json.to_string()));
        read(self.send(method, uri, "application/json", body).await).await
    }

    /// Uploads a file as the owner.
    pub async fn upload(&self, uri: &str, bytes: Vec<u8>) -> (StatusCode, Value) {
        let kind = "application/octet-stream";
        read(self.send("POST", uri, kind, bytes.into()).await).await
    }

    /// Sends a request as the owner and gives the answer as it is.
    pub async fn send(&self, method: &str, uri: &str, kind: &str, body: Body) -> Response {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::HOST, "127.0.0.1:4141")
            .header(header::ORIGIN, "http://127.0.0.1:4141")
            .header(header::AUTHORIZATION, format!("Bearer {}", self.bearer))
            .header(header::CONTENT_TYPE, kind)
            .body(body)
            .unwrap();
        self.app.clone().oneshot(request).await.unwrap()
    }

    /// Opens the event stream of a space, as a script does.
    pub async fn open_stream(&self, space_id: &SpaceId) -> EventStream {
        let bearer = format!("Bearer {}", self.bearer);
        self.open_stream_with(space_id, header::AUTHORIZATION, &bearer)
            .await
    }

    /// Opens the event stream of a space with one credential header.
    pub async fn open_stream_with(
        &self,
        space_id: &SpaceId,
        name: header::HeaderName,
        value: &str,
    ) -> EventStream {
        let request = Request::builder()
            .uri(format!("/api/v1/spaces/{space_id}/events"))
            .header(header::HOST, "127.0.0.1:4141")
            .header(header::ORIGIN, "http://127.0.0.1:4141")
            .header(name, value)
            .body(Body::empty())
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        EventStream(response.into_body().into_data_stream())
    }

    /// The live runtime with this server's services, without sandboxes.
    pub fn live_runtime(&self) -> CrabRuntime {
        CrabRuntime::new(CrabRuntimeConfig {
            data_dir: self.services.data_dir.clone(),
            model: "subq/test".to_string(),
            sandcrab: Default::default(),
            api_key: "test".to_string(),
        })
        .unwrap()
        .with_services(self.services.clone())
    }
}

pub struct EventStream(BodyDataStream);

impl EventStream {
    /// The next event, `None` at the end of the stream, or an error if nothing comes in time.
    pub async fn next(&mut self, timeout: Duration) -> Result<Option<EventEnvelope>, Elapsed> {
        let frame = tokio::time::timeout(timeout, self.0.next()).await?;
        Ok(frame.map(|frame| {
            let text = String::from_utf8(frame.unwrap().to_vec()).unwrap();
            serde_json::from_str(text.strip_prefix("data: ").unwrap()).unwrap()
        }))
    }
}

/// A server with one bootstrapped space and one thread.
pub struct Fixture {
    server: Server,
    pub space_dir: PathBuf,
    pub space_id: SpaceId,
    pub thread_id: ThreadId,
}

impl Deref for Fixture {
    type Target = Server;

    fn deref(&self) -> &Server {
        &self.server
    }
}

impl Fixture {
    pub fn new(delay_ms: u64) -> Self {
        Self::on(Server::new(delay_ms))
    }

    pub fn with_runtime(runtime: Arc<dyn Runtime>) -> Self {
        Self::on(Server::with_runtime(runtime))
    }

    fn on(server: Server) -> Self {
        let space_dir = server.tmp.path().join("space");
        bootstrap_space(&space_dir, "Test Space").unwrap();
        let space = load_and_validate_space(&space_dir, &"pending".into())
            .unwrap()
            .space_yaml;
        let (rec, _) = server
            .storage
            .register_or_open_space(
                &space_dir.to_string_lossy(),
                &space.id,
                &space.title,
                &space.main_agent,
                &space.default_model,
            )
            .unwrap();
        load_with_agent_rows(&server.storage, &space_dir, &rec.id).unwrap();
        let thread = server
            .storage
            .create_thread(&rec.id, &"polvo".into(), "Chat")
            .unwrap();
        Self {
            server,
            space_dir,
            space_id: rec.id,
            thread_id: thread.id,
        }
    }

    pub fn add_agent(&self, id: &str, name: &str) {
        add_agent(&self.storage, &self.space_dir, &self.space_id, id, name);
    }
}

pub fn add_agent(storage: &Storage, space_dir: &Path, space_id: &SpaceId, id: &str, name: &str) {
    let request = CreateAgentRequest {
        id: Some(id.into()),
        name: name.to_string(),
        purpose: Some(name.to_string()),
        ..Default::default()
    };
    create_specialist_agent(
        space_dir,
        space_id,
        &"polvo".into(),
        &request,
        Some(storage),
    )
    .unwrap();
}

pub async fn wait_until(timeout: Duration, mut reached: impl FnMut() -> bool) {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if reached() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("condition not reached in time");
}

/// Installs the extension `echo` in the data folder: its action `say` is `script` for `sh`, run
/// by a stand-in for the sandbox. It wants one secret and may have a channel.
pub fn install_echo(fx: &Fixture, script: &str) {
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/fake_action_sandbox.sh"
    );
    // SAFETY: every test of this process sets the same value, and no other test starts a sandbox.
    unsafe { std::env::set_var("POLVO_SANDBOX_COMMAND", fixture) };
    let dir = fx.services.data_dir.join("extensions/echo");
    std::fs::create_dir_all(&dir).unwrap();
    let manifest = json!({
        "api": 0,
        "title": "Echo",
        "credentials": [{ "key": "token", "label": "Token" }],
        "settings": [{ "key": "channel", "label": "Channel" }],
        "actions": { "say": { "description": "Says it", "run": ["sh", "say.sh"] } },
    });
    std::fs::write(dir.join("extension.yaml"), manifest.to_string()).unwrap();
    std::fs::write(dir.join("say.sh"), script).unwrap();
}

pub const ECHO_TOKEN: &str = "tok-made-up-secret";

/// The space connects `echo`, or with `false` removes the connection.
pub async fn connect_echo(fx: &Fixture, connect: bool) {
    let uri = format!("/api/v1/spaces/{}/extensions/echo", fx.space_id);
    let (status, body) = if connect {
        let sent =
            json!({ "credentials": { "token": ECHO_TOKEN }, "settings": { "channel": "C1" } });
        fx.http("PUT", &uri, Some(sent)).await
    } else {
        fx.http("DELETE", &uri, None).await
    };
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// The server runs two actions at once, and to that rule all tests of one file are one server.
/// A test that counts on the places holds this until its end: one that needs both, or keeps one
/// while it waits for another. Two such tests at once would wait for each other forever. A test
/// whose actions only run and end needs nothing: it waits for its turn.
pub async fn the_action_places() -> tokio::sync::MutexGuard<'static, ()> {
    static PLACES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    PLACES.lock().await
}

/// As Slack signs: `v0=` and the HMAC-SHA256 of `v0:<time>:<body>`.
pub fn signature(secret: &str, time: i64, body: &[u8]) -> String {
    let signed = [format!("v0:{time}:").as_bytes(), body].concat();
    format!("v0={}", hmac_sha256(secret, &signed))
}

/// RFC 2104, as hex. Over the body alone, it is how GitHub and Cal.com sign.
pub fn hmac_sha256(secret: &str, text: &[u8]) -> String {
    let mut key = [0u8; 64];
    key[..secret.len()].copy_from_slice(secret.as_bytes());
    let mut inner = Sha256::new();
    inner.update(key.map(|b| b ^ 0x36));
    inner.update(text);
    let mut outer = Sha256::new();
    outer.update(key.map(|b| b ^ 0x5c));
    outer.update(inner.finalize());
    hex::encode(outer.finalize())
}

/// A request as a service sends it: no cookie, no bearer and no `Origin`.
pub fn signed_request(
    path: &str,
    time: i64,
    signature: &str,
    body: impl Into<Body>,
) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(path)
        .header(header::HOST, "127.0.0.1:4141")
        .header("x-slack-request-timestamp", time.to_string())
        .header("x-slack-signature", signature)
        .body(body.into())
        .unwrap()
}

pub fn from_slack() -> OutsideSource {
    OutsideSource {
        service: "slack".parse().unwrap(),
        sender: "U123".to_string(),
    }
}

impl Fixture {
    /// A new chat of the main agent that a message from Slack starts. Its turn is queued.
    pub fn outside_chat(&self, text: &str) -> (ThreadId, EnqueueSendResult) {
        let chat = (self.storage)
            .create_thread(&self.space_id, &"polvo".into(), "From Slack")
            .unwrap();
        let queued = self.hear_from_outside(&chat.id, text);
        (chat.id, queued)
    }

    /// Queues a message from Slack in a chat, which can be the owner's until then.
    pub fn hear_from_outside(&self, chat: &ThreadId, text: &str) -> EnqueueSendResult {
        let message = NewMessage {
            role: MessageRole::Outside,
            from_thread_id: None,
            step_outcome: None,
            delegated_by: None,
            source: Some(&from_slack()),
            posted_as: None,
            text,
        };
        let queued = self.storage.enqueue(
            &self.space_id,
            "extension",
            &"event-1".into(),
            chat,
            message,
            &payload_hash(&text),
        );
        queued.unwrap()
    }
}

/// Saves a made-up sign-in of Claude Code, as Claude Code does.
pub fn save_claude_login(data_dir: &Path, token: &str, seconds_left: i64) {
    let folder = data_dir.join("oauth/claude");
    std::fs::create_dir_all(&folder).unwrap();
    let ends = (chrono::Utc::now().timestamp() + seconds_left) * 1000;
    let login = json!({ "claudeAiOauth": { "accessToken": token, "expiresAt": ends } });
    std::fs::write(folder.join(".credentials.json"), login.to_string()).unwrap();
}

/// Puts two scripts where Polvo installs Claude Code and its adapter, so it installs neither.
pub fn add_claude_programs(data_dir: &Path, claude: &str, adapter: &str) {
    let root = polvo::vendor::payload_root(data_dir);
    let dist = "claude-agent-acp/node_modules/@agentclientprotocol/claude-agent-acp/dist";
    let ready = polvo::vendor::ready_text();
    for (file, text) in [
        ("READY", ready.as_str()),
        ("bin/claude", claude),
        ("bin/agy", ""),
        (&format!("{dist}/index.js"), adapter),
    ] {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(&path, mode).unwrap();
    }
}
