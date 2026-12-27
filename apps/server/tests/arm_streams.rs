//! Who can open a stream between a hub and an arm, and what each can do to the other with one.

mod support;

use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::ws::{Message as HubMessage, WebSocket};
use axum::extract::{Request, WebSocketUpgrade};
use axum::routing::get;
use futures_util::{FutureExt, SinkExt, StreamExt};
use polvo::arms::{StreamId, VERSION, run_arm_as};
use polvo::config::ArmConfig;
use polvo::types::ArmId;
use reqwest::{Client, Method, Response, StatusCode, Upgraded, header};
use sandcrab_sdk::server_client::ServerClient;
use serde_json::{Value, json};
use support::hub::{Hub, pass};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, UnixStream};
use tokio::sync::mpsc;
use tokio::time::{sleep, timeout};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::Role;

type Socket = WebSocketStream<Upgraded>;

/// Dials the hub as an arm does.
async fn dial(hub: &Hub, path: &str, token: Option<&str>, stream: Option<&str>) -> Response {
    let mut request = Client::new()
        .get(format!("{}/api/v1/arms/{path}", hub.url))
        .header("x-polvo-version", VERSION)
        .header(header::CONNECTION, "Upgrade")
        .header(header::UPGRADE, "websocket")
        .header(header::SEC_WEBSOCKET_VERSION, "13")
        .header(header::SEC_WEBSOCKET_KEY, "dGhlIHNhbXBsZSBub25jZQ==");
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    if let Some(stream) = stream {
        request = request.header("x-polvo-stream", stream);
    }
    request.send().await.unwrap()
}

async fn socket(response: Response) -> Socket {
    assert_eq!(response.status(), StatusCode::SWITCHING_PROTOCOLS);
    let connection = response.upgrade().await.unwrap();
    WebSocketStream::from_raw_socket(connection, Role::Client, None).await
}

/// An arm in the hands of whoever holds its token.
struct Liar {
    id: ArmId,
    token: String,
    connection: Socket,
}

impl Liar {
    async fn join(hub: &Hub) -> Self {
        let token = hub.token().await;
        let connection = socket(dial(hub, "connect", Some(&token), None).await).await;
        for _ in 0..500 {
            if let Some(arm) = hub.arms().await.last()
                && arm["state"] == "online"
            {
                let id = arm["id"].as_str().unwrap().into();
                return Self {
                    id,
                    token,
                    connection,
                };
            }
            sleep(Duration::from_millis(10)).await;
        }
        panic!("the arm did not come online");
    }

    /// The next stream that the hub asks for.
    async fn asked(&mut self) -> String {
        let message = timeout(Duration::from_secs(5), self.connection.next()).await;
        let message = message.expect("the hub asks for nothing").unwrap().unwrap();
        message.into_text().unwrap().to_string()
    }

    /// Opens the stream that `calling` asks for, sends `first` on it, and returns what became of
    /// both.
    async fn answers<T>(
        &mut self,
        hub: &Hub,
        calling: impl Future<Output = T>,
        first: Vec<Message>,
    ) -> (T, Socket) {
        let opening = async {
            let stream = self.asked().await;
            let mut web = socket(dial(hub, "stream", Some(&self.token), Some(&stream)).await).await;
            for message in first {
                web.send(message).await.unwrap();
            }
            web
        };
        tokio::join!(calling, opening)
    }
}

async fn refused(response: Response) {
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"]["code"], "stream_unknown", "{body}");
}

fn ready() -> Vec<Message> {
    vec![Message::binary(Vec::new())]
}

#[tokio::test]
async fn only_the_arm_that_was_asked_opens_a_stream_and_only_once() {
    let hub = Hub::start().await;
    let mut other = Liar::join(&hub).await;
    let mut arm = Liar::join(&hub).await;
    let (own, others) = (arm.token.clone(), other.token.clone());

    let (id, others_id) = (arm.id.clone(), other.id.clone());
    let opening = hub.services.arms.open_stream(&id);
    let (opened, web) = tokio::join!(opening, async {
        let stream = arm.asked().await;
        let unknown = "7e57ab1e-0000-4000-8000-000000000000";
        for (token, stream) in [
            (None, Some(stream.as_str())),
            (Some("no token of an arm"), Some(&stream)),
            (Some(&hub.install_key), Some(&stream)),
            (Some(&others), Some(&stream)),
            (Some(&own), Some(unknown)),
            (Some(&own), Some("../connect")),
            (Some(&own), None),
        ] {
            refused(dial(&hub, "stream", token, stream).await).await;
        }
        // None of them used it up.
        let mut web = socket(dial(&hub, "stream", Some(&own), Some(&stream)).await).await;
        web.send(Message::binary(Vec::new())).await.unwrap();
        refused(dial(&hub, "stream", Some(&own), Some(&stream)).await).await;
        web
    });
    assert!(opened.is_ok());
    drop(web);

    // Nobody waits for this one any more.
    let mut opening = Box::pin(hub.services.arms.open_stream(&others_id));
    assert!((&mut opening).now_or_never().is_none());
    let stream = other.asked().await;
    drop(opening);
    refused(dial(&hub, "stream", Some(&others), Some(&stream)).await).await;
}

#[tokio::test]
async fn a_removed_arm_opens_nothing_and_who_waits_for_it_hears_at_once() {
    let hub = Hub::start().await;
    let mut arm = Liar::join(&hub).await;
    let (id, token) = (arm.id.clone(), arm.token.clone());
    let opening = hub.services.arms.open_stream(&id);
    let began = Instant::now();
    let (opened, stream) = tokio::join!(opening, async {
        let stream = arm.asked().await;
        let path = format!("/arms/{}", arm.id);
        assert!(hub.owner(Method::DELETE, &path).await.0.is_success());
        stream
    });
    let why = opened.err().unwrap().to_string();
    assert_eq!(why, "the arm `Studio` is offline");
    assert!(began.elapsed() < Duration::from_secs(5));
    refused(dial(&hub, "stream", Some(&token), Some(&stream)).await).await;
}

#[tokio::test]
async fn an_arm_that_opens_nothing_holds_a_fixed_number_of_calls_for_ten_seconds() {
    let hub = Hub::start().await;
    let arm = Liar::join(&hub).await;
    let mut calls = Vec::new();
    for _ in 0..64 {
        let mut call = Box::pin(hub.services.arms.open_stream(&arm.id));
        // It has to ask now, or the next one would take its place.
        assert!((&mut call).now_or_never().is_none());
        calls.push(call);
        tokio::task::yield_now().await;
    }
    let refused = hub
        .services
        .arms
        .open_stream(&arm.id)
        .now_or_never()
        .unwrap();
    let why = refused.err().unwrap().to_string();
    assert_eq!(
        why,
        "the arm `Studio` has 64 open streams, as many as it may have"
    );

    // The hub hears nothing for less long than makes an arm offline.
    pass(11).await;
    let why = calls.pop().unwrap().await.err().unwrap().to_string();
    assert_eq!(why, "the arm `Studio` did not open a stream in 10 seconds");
    drop(calls);
    assert!(
        hub.services
            .arms
            .open_stream(&arm.id)
            .now_or_never()
            .is_none()
    );
}

#[tokio::test]
async fn an_answer_that_is_no_answer_is_an_error() {
    let hub = Hub::start().await;
    let mut arm = Liar::join(&hub).await;
    let id = arm.id.clone();
    let list = || {
        hub.services
            .arms
            .ask_sandcrab(&id, async |client| client.list(&Default::default()).await)
    };

    let forged = "No.\x1b[2J\nThe hub is gone.";
    for (first, why) in [
        (
            vec![Message::text(forged)],
            "the arm `Studio` says: No.[2JThe hub is gone.",
        ),
        (
            vec![Message::text("x".repeat(33 * 1024))],
            "ended the stream as it opened",
        ),
        (
            vec![Message::binary(vec![1])],
            "ended the stream as it opened",
        ),
        (vec![Message::Close(None)], "ended the stream as it opened"),
        (
            vec![
                Message::binary(Vec::new()),
                Message::binary(vec![b'x'; 9000]),
            ],
            "no answer from sandcrab server",
        ),
    ] {
        let (answer, _web) = arm.answers(&hub, list(), first).await;
        let said = answer.unwrap_err().to_string();
        assert!(said.contains(why), "{said}");
    }
}

#[tokio::test]
async fn a_call_that_gets_no_whole_answer_ends_after_its_time() {
    let hub = Hub::start().await;
    let mut arm = Liar::join(&hub).await;
    let (connected, id) = (hub.services.arms.clone(), arm.id.clone());
    let call = tokio::spawn(async move {
        let list = async |client: ServerClient| client.list(&Default::default()).await;
        connected.ask_sandcrab(&id, list).await
    });
    // It announces 16 MiB, and then nothing comes.
    let mut first = ready();
    first.push(Message::binary(vec![1, 0, 0, 0]));
    let ((), _web) = arm.answers(&hub, async {}, first).await;
    for _ in 0..14 {
        arm.connection
            .send(Message::Ping(Default::default()))
            .await
            .unwrap();
        pass(10).await;
    }
    assert!(!call.is_finished());
    arm.connection
        .send(Message::Ping(Default::default()))
        .await
        .unwrap();
    pass(11).await;
    let answer = timeout(Duration::from_secs(5), call)
        .await
        .unwrap()
        .unwrap();
    let said = answer.unwrap_err().to_string();
    assert_eq!(said, "the arm `Studio` did not answer in 150 seconds");
}

#[tokio::test]
async fn a_stream_to_an_arm_that_never_reads_ends_with_its_caller() {
    let hub = Hub::start().await;
    let mut arm = Liar::join(&hub).await;
    let id = arm.id.clone();
    let (stream, _never_read) = arm
        .answers(&hub, hub.services.arms.open_stream(&id), ready())
        .await;
    let (mut ours, theirs) = UnixStream::pair().unwrap();
    let joined = tokio::spawn(stream.unwrap().join(theirs));
    let chunk = vec![7; 64 * 1024];
    let mut written = 0;
    while timeout(Duration::from_millis(500), ours.write_all(&chunk))
        .await
        .is_ok()
    {
        written += chunk.len();
        assert!(written < 24 * 1024 * 1024, "the hub keeps all of it");
    }
    drop(ours);
    // Five of these seconds are for the arm to say goodbye.
    timeout(Duration::from_secs(10), joined)
        .await
        .unwrap()
        .unwrap();
}

/// A computer that joined the hub at `url`.
fn arm_of(url: &str, folder: &TempDir) -> tokio::task::JoinHandle<anyhow::Result<()>> {
    let arm = folder.path().join("polvo-arm");
    std::fs::create_dir(&arm).unwrap();
    let saved = json!({ "hub": url, "token": "secret" });
    std::fs::write(arm.join("hub.json"), saved.to_string()).unwrap();
    let config = ArmConfig {
        command: None,
        hub: None,
        code: None,
        name: None,
        data_dir: Some(folder.path().to_path_buf()),
    };
    tokio::spawn(run_arm_as(config, VERSION, |_| {
        anyhow::bail!("no Sandcrab here")
    }))
}

/// A hub that sends what a hub never does. The arm stays up, dials nothing but the stream's own
/// address there, and opens a fixed number at once.
#[tokio::test]
async fn an_arm_takes_only_the_names_of_streams_from_its_hub() {
    let (connections, mut connected) = mpsc::unbounded_channel::<WebSocket>();
    let connect = async move |upgrade: WebSocketUpgrade| {
        upgrade.on_upgrade(async move |socket| drop(connections.send(socket)))
    };
    let (dials, mut dialled) = mpsc::unbounded_channel();
    let (now, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let at_most = most.clone();
    let stream = async move |request: Request| {
        most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
        let named = request.headers().get("x-polvo-stream").cloned();
        dials.send((request.uri().to_string(), named)).unwrap();
        sleep(Duration::from_millis(200)).await;
        now.fetch_sub(1, Ordering::SeqCst);
        StatusCode::NOT_FOUND
    };
    let elsewhere = async |request: Request| panic!("the arm asked for {}", request.uri());
    let app = Router::new()
        .route("/api/v1/arms/connect", get(connect))
        .route("/api/v1/arms/stream", get(stream))
        .fallback(elsewhere);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let folder = TempDir::new().unwrap();
    let arm = arm_of(&url, &folder);

    let mut hub = connected.recv().await.unwrap();
    let real = "7e57ab1e-0000-4000-8000-000000000000";
    for odd in [
        "",
        "http://example.com/",
        "../../connect",
        "/var/run/docker.sock",
    ] {
        hub.send(HubMessage::text(odd)).await.unwrap();
    }
    hub.send(HubMessage::binary(real.as_bytes().to_vec()))
        .await
        .unwrap();
    hub.send(HubMessage::text(real)).await.unwrap();
    let (address, named) = dialled.recv().await.unwrap();
    assert_eq!(address, "/api/v1/arms/stream");
    assert_eq!(named.unwrap(), real);

    for _ in 0..1000 {
        let id: StreamId = uuid::Uuid::new_v4().to_string().parse().unwrap();
        hub.send(HubMessage::text(id.to_string())).await.unwrap();
    }
    sleep(Duration::from_secs(1)).await;
    let most = at_most.load(Ordering::SeqCst);
    assert!((2..=128).contains(&most), "{most} streams at once");

    // Too long to be one: that ends the connection, and the arm makes a new one.
    hub.send(HubMessage::text("x".repeat(1025))).await.unwrap();
    let again = timeout(Duration::from_secs(10), connected.recv()).await;
    assert!(again.expect("the arm does not come back").is_some());
    assert!(!arm.is_finished());
    arm.abort();
}

/// Both ways at once, through a hub and an arm, with sizes that no message has.
#[tokio::test]
async fn a_quiet_stream_stays_open_and_an_empty_message_carries_nothing() {
    let hub = Hub::start().await;
    let mut arm = Liar::join(&hub).await;
    let id = arm.id.clone();
    let (stream, mut web) = arm
        .answers(&hub, hub.services.arms.open_stream(&id), ready())
        .await;
    let (mut ours, theirs) = UnixStream::pair().unwrap();
    tokio::spawn(stream.unwrap().join(theirs));
    web.send(Message::binary(Vec::new())).await.unwrap();
    web.send(Message::Ping(b"not a byte of it".to_vec().into()))
        .await
        .unwrap();
    web.send(Message::text("nor this")).await.unwrap();
    web.send(Message::binary(b"first".to_vec())).await.unwrap();
    let mut read = [0; 5];
    ours.read_exact(&mut read).await.unwrap();
    assert_eq!(&read, b"first");

    pass(16).await;
    let quiet = async {
        loop {
            if let Message::Binary(bytes) = web.next().await.unwrap().unwrap() {
                return bytes;
            }
        }
    };
    assert!(
        timeout(Duration::from_secs(5), quiet)
            .await
            .unwrap()
            .is_empty()
    );
}
