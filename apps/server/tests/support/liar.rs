//! An arm that says what no arm of Polvo says.

use std::future::Future;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use polvo::arms::VERSION;
use polvo::types::ArmId;
use reqwest::{Client, Response, StatusCode, Upgraded, header};
use sandcrab_sdk::protocol::{RecordKind, encode_record};
use serde_json::{Value, json};
use tokio::time::{sleep, timeout};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::Role;

use super::hub::Hub;

pub type Socket = WebSocketStream<Upgraded>;

/// Dials the hub as an arm does.
pub async fn dial(hub: &Hub, path: &str, token: Option<&str>, stream: Option<&str>) -> Response {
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

pub async fn socket(response: Response) -> Socket {
    assert_eq!(response.status(), StatusCode::SWITCHING_PROTOCOLS);
    let connection = response.upgrade().await.unwrap();
    WebSocketStream::from_raw_socket(connection, Role::Client, None).await
}

/// An arm in the hands of whoever holds its token.
pub struct Liar {
    pub id: ArmId,
    pub token: String,
    pub connection: Socket,
}

impl Liar {
    pub async fn join(hub: &Hub) -> Self {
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
    pub async fn asked(&mut self) -> String {
        let message = timeout(Duration::from_secs(5), self.connection.next()).await;
        let message = message.expect("the hub asks for nothing").unwrap().unwrap();
        message.into_text().unwrap().to_string()
    }

    /// Opens the stream that `calling` asks for, sends `first` on it, and returns what became of
    /// both.
    pub async fn answers<T>(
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

    /// Answers the next call to its Sandcrab with whatever `answer` makes of the method. For a
    /// program that is started, this is what the program prints before it ends well.
    pub async fn serves(&mut self, hub: &Hub, answer: impl Fn(&str) -> Value) {
        let ((), mut web) = self.answers(hub, async {}, ready()).await;
        let mut read = Vec::new();
        for _ in 0..2 {
            let request = loop {
                if let Some(length) = read.first_chunk::<4>() {
                    let end = 4 + u32::from_be_bytes(*length) as usize;
                    if read.len() >= end {
                        let request: Value = serde_json::from_slice(&read[4..end]).unwrap();
                        read.drain(..end);
                        break request;
                    }
                }
                if let Message::Binary(bytes) = web.next().await.unwrap().unwrap() {
                    read.extend_from_slice(&bytes);
                }
            };
            let method = request["method"].as_str().unwrap();
            let program = method == "process.spawn";
            let result = match method {
                "server.hello" => json!({
                    "server_version": "0", "api_version": "1.0", "features": [], "backend": "docker",
                    "limits": {
                        "max_connections": 1, "max_requests_in_flight": 1, "max_sandboxes": 4,
                        "max_processes_per_sandbox": 1, "max_mounts": 1, "max_vcpu": 2,
                        "max_memory_mb": 4096, "max_pids": 1, "max_nofile": 1,
                        "default_ttl_secs": 1, "max_ttl_secs": 1, "max_disk_mb": 1,
                    },
                }),
                "process.spawn" => json!({ "process_id": request["params"]["process_id"] }),
                method => answer(method),
            };
            let said = json!({ "jsonrpc": "2.0", "id": request["id"], "result": result });
            let said = said.to_string();
            let mut frame = (said.len() as u32).to_be_bytes().to_vec();
            frame.extend_from_slice(said.as_bytes());
            if program {
                let printed = answer(method);
                let printed = printed.as_str().unwrap().as_bytes();
                frame.extend(encode_record(RecordKind::Stdout, printed).unwrap());
                let exit = json!({ "code": 0, "signal": null, "stderr_tail": "", "timed_out": false,
                    "cancelled": false, "overflow": false, "tree_clean": true, "duration_ms": 1 });
                let exit = exit.to_string();
                frame.extend(encode_record(RecordKind::Exit, exit.as_bytes()).unwrap());
            }
            for part in frame.chunks(16 * 1024) {
                web.send(Message::binary(part.to_vec())).await.unwrap();
            }
            if program {
                break;
            }
        }
        // Until the hub has read it all.
        while let Some(Ok(_)) = web.next().await {}
    }
}

pub fn ready() -> Vec<Message> {
    vec![Message::binary(Vec::new())]
}
