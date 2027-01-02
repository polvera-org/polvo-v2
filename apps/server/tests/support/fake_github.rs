//! A stand-in for GitHub's API, for the actions of the GitHub extension. The stand-in for the
//! sandbox runs `pull_request.py` on the host, so the tests need `python3`.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Mutex, OnceLock};

use serde_json::{Value, json};

/// The account of the token, as `GET /user` answers.
pub const ME: u64 = 7;

/// What GitHub has at each path, without the query for a page. A list is answered in pages.
static HAS: Mutex<Option<HashMap<String, Value>>> = Mutex::new(None);
/// What it was asked: the method, the path, the `Authorization` header and the body.
static ASKED: Mutex<Vec<(String, String, String, Value)>> = Mutex::new(Vec::new());

/// Starts the stand-in once for all tests, and points the program at it. It answers what
/// [`has`] gave it, and 404 for the rest. A posted comment is added to the comments there. Two
/// repositories fail: `http/<code>` with that code, and a post to `octo/gone` by closing the
/// connection without an answer.
pub fn fake_github() {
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
            std::env::set_var("GITHUB_API_URL", url);
            std::env::set_var("POLVO_SANDBOX_COMMAND", sandbox);
        }
        has("/user", json!({ "id": ME, "login": "octobot" }));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                serve(stream.unwrap());
            }
        });
    });
}

/// Puts `value` at `path`, for the tests that use this repository.
pub fn has(path: &str, value: Value) {
    let mut has = HAS.lock().unwrap();
    has.get_or_insert_default().insert(path.into(), value);
}

/// What GitHub was asked about a repository: `GET /…` or `POST /…`, in order.
pub fn asked(repository: &str) -> Vec<String> {
    let asked = ASKED.lock().unwrap();
    let about = asked
        .iter()
        .filter(|(_, path, ..)| path.contains(&format!("/{repository}/")));
    about
        .map(|(method, path, auth, _)| {
            assert_eq!(auth, "Bearer made-up-token");
            format!("{method} {path}")
        })
        .collect()
}

/// The texts of the comments that were posted in a repository.
pub fn posted(repository: &str) -> Vec<String> {
    let asked = ASKED.lock().unwrap();
    let posts = asked
        .iter()
        .filter(|(method, path, ..)| method == "POST" && path.contains(&format!("/{repository}/")));
    posts
        .map(|(.., body)| body["body"].as_str().unwrap().to_string())
        .collect()
}

fn serve(mut stream: TcpStream) {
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
    let body: Value = serde_json::from_slice(&body).unwrap_or_default();
    let mut words = first.split(' ');
    let (method, target) = (words.next().unwrap(), words.next().unwrap());
    let asked = (method.into(), target.into(), auth, body.clone());
    ASKED.lock().unwrap().push(asked);
    if method == "POST" && target.contains("/octo/gone/") {
        return;
    }
    let (status, answer) = answer_to(method, target, body);
    let answer = answer.to_string();
    let head = format!("HTTP/1.1 {status} X\r\nContent-Type: application/json");
    let length = answer.len();
    write!(
        stream,
        "{head}\r\nConnection: close\r\nContent-Length: {length}\r\n\r\n{answer}"
    )
    .unwrap();
}

fn answer_to(method: &str, target: &str, body: Value) -> (u16, Value) {
    if let Some(rest) = target.strip_prefix("/repos/http/") {
        let code = rest.split('/').next().unwrap().parse().unwrap();
        return (code, json!({ "message": "Made up" }));
    }
    let (path, page) = match target.split_once("per_page=100&page=") {
        Some((path, page)) => (path.trim_end_matches(['?', '&']), page.parse().unwrap()),
        None => (target, 1),
    };
    let mut has = HAS.lock().unwrap();
    let Some(found) = has.get_or_insert_default().get_mut(path) else {
        return (404, json!({ "message": "Not Found" }));
    };
    if method == "POST" {
        let comments = found.as_array_mut().unwrap();
        let url = format!("https://github.com/comment/{}", comments.len());
        comments.push(json!({ "user": { "id": ME }, "body": body["body"] }));
        return (201, json!({ "html_url": url }));
    }
    let mut answer = found.clone();
    for list in [None, Some("workflow_runs"), Some("jobs")] {
        let list = match list {
            None => Some(&mut answer),
            Some(key) => answer.get_mut(key),
        };
        if let Some(Value::Array(items)) = list {
            *items = items
                .iter()
                .skip((page - 1) * 100)
                .take(100)
                .cloned()
                .collect();
        }
    }
    (200, answer)
}
