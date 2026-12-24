//! A stand-in for Slack's API, for `slack.post`. The stand-in for the sandbox runs `post.py` on
//! the host, so the tests need `python3`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Mutex, OnceLock};

use serde_json::{Value, json};

/// What the stand-in for Slack was sent: the path, the `Authorization` header and the body.
pub static SENT: Mutex<Vec<(String, String, Value)>> = Mutex::new(Vec::new());

/// Starts the stand-in for Slack once for all tests, and points `post.py` at it. It takes a
/// message as Slack does, and refuses one for a channel whose name is an error code. Two
/// channels take one message and then fail: `C-BUSY` with HTTP 429, and `C-GONE` by closing the
/// connection without an answer.
pub fn fake_slack() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let sandbox = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/fake_action_sandbox.sh"
        );
        // SAFETY: set once, before any test starts a program.
        unsafe {
            std::env::set_var("SLACK_API_URL", url);
            std::env::set_var("POLVO_SANDBOX_COMMAND", sandbox);
        }
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let (mut first, mut auth, mut length) = (String::new(), String::new(), 0);
                reader.read_line(&mut first).unwrap();
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    let Some((name, value)) = line.trim().split_once(": ") else {
                        break;
                    };
                    match name.to_ascii_lowercase().as_str() {
                        "authorization" => auth = value.to_string(),
                        "content-length" => length = value.parse().unwrap(),
                        _ => {}
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let body: Value = serde_json::from_slice(&body).unwrap();
                let channel = body["channel"].as_str().unwrap_or_default().to_string();
                let path = first.split(' ').nth(1).unwrap_or_default().to_string();
                let mut sent = SENT.lock().unwrap();
                let before = sent.iter().filter(|(_, _, b)| b["channel"] == channel);
                let again = before.count() > 0;
                if again && channel == "C-GONE" {
                    sent.push((path, auth, body));
                    continue;
                }
                if again && channel == "C-BUSY" {
                    sent.push((path, auth, body));
                    let head = "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 1";
                    write!(stream, "{head}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").unwrap();
                    continue;
                }
                let answer = match channel.strip_prefix("C-") {
                    Some(_) => json!({ "ok": true, "channel": channel, "ts": format!("17.{}", sent.len()) }),
                    // A broken Slack that repeats the token: Polvo masks it.
                    None if channel == "echo" => json!({ "ok": false, "error": auth }),
                    None => json!({ "ok": false, "error": channel, "needed": "chat:write" }),
                };
                sent.push((path, auth, body));
                let answer = answer.to_string();
                let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close";
                write!(stream, "{head}\r\nContent-Length: {}\r\n\r\n{answer}", answer.len()).unwrap();
            }
        });
    });
}

/// The messages that the channel got, in order. Each test has channels of its own.
pub fn sent_to(channel: &str) -> Vec<Value> {
    let sent = SENT.lock().unwrap();
    let to_channel = sent
        .iter()
        .filter(|(_, _, body)| body["channel"] == channel);
    to_channel.map(|(_, _, body)| body.clone()).collect()
}
