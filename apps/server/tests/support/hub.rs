//! A real hub on a socket, and `polvo arm` as the owner starts it.

use std::path::Path;
use std::process::{Output, Stdio};
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use polvo::auth::AuthService;
use polvo::http::{AppState, build_router};
use polvo::runtime::crab::CrabRuntimeServices;
use polvo::runtime::{Runtime, ScriptedRuntime};
use polvo::storage::Storage;
use polvo::turns::Turns;
use reqwest::{Client, Method, StatusCode};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, BufReader, Lines};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::{Child, ChildStdout, Command};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::timeout;

pub struct Hub {
    pub data: TempDir,
    pub app: Router,
    pub url: String,
    pub install_key: String,
    pub storage: Storage,
    pub turns: Turns,
    pub services: CrabRuntimeServices,
}

impl Hub {
    pub async fn start() -> Self {
        Self::start_behind(None).await
    }

    /// A hub that arms also reach by another address, as through a proxy.
    pub async fn start_behind(public_url: Option<&str>) -> Self {
        Self::start_with(Arc::new(ScriptedRuntime::new(0)), public_url).await
    }

    pub async fn start_with(runtime: Arc<dyn Runtime>, public_url: Option<&str>) -> Self {
        let data = TempDir::new().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let auth = AuthService::initialize(data.path(), port, false).unwrap();
        auth.set_password("correct horse").unwrap();
        let auth = auth.with_public_url(public_url.map(|url| url.parse().unwrap()));
        let install_key = auth.install_key().to_string();
        let services = CrabRuntimeServices::open(data.path().to_path_buf()).unwrap();
        let storage = services.storage.clone();
        let state = AppState::new(auth, services.clone(), runtime, "scripted").unwrap();
        let turns = state.turns.clone();
        let app = build_router(state);
        let served = app.clone();
        tokio::spawn(async move { axum::serve(listener, served).await.unwrap() });
        Self {
            data,
            app,
            url: format!("http://127.0.0.1:{port}"),
            install_key,
            storage,
            turns,
            services,
        }
    }

    /// Sends a request as the owner.
    pub async fn owner(&self, method: Method, path: &str) -> (StatusCode, Value) {
        self.owner_sends(method, path, None).await
    }

    pub async fn owner_sends(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = Client::new()
            .request(method, format!("{}/api/v1{path}", self.url))
            .bearer_auth(&self.install_key);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.unwrap();
        let status = response.status();
        (status, response.json().await.unwrap_or_default())
    }

    pub async fn make_code(&self) -> String {
        let (status, body) = self.owner(Method::POST, "/arms/codes").await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["code"].as_str().unwrap().to_string()
    }

    /// Joins without the program and returns the token.
    pub async fn token(&self) -> String {
        let body = json!({ "code": self.make_code().await, "name": "Studio" });
        let join = Client::new().post(format!("{}/api/v1/arms/join", self.url));
        let joined: Value = join.json(&body).send().await.unwrap().json().await.unwrap();
        joined["token"].as_str().unwrap().to_string()
    }

    pub async fn arms(&self) -> Vec<Value> {
        let (status, body) = self.owner(Method::GET, "/arms").await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["arms"].as_array().unwrap().clone()
    }

    /// Everything in the hub's data folder, the database and its log included.
    pub fn files_hold(&self, text: &str) -> bool {
        std::fs::read_dir(self.data.path()).unwrap().any(|entry| {
            let bytes = std::fs::read(entry.unwrap().path()).unwrap_or_default();
            bytes
                .windows(text.len())
                .any(|part| part == text.as_bytes())
        })
    }

    /// Joins with a new code and stays connected.
    pub async fn arm(&self, folder: &Path) -> RunningArm {
        let code = self.make_code().await;
        self.join(folder, &code).await
    }

    pub async fn join(&self, folder: &Path, code: &str) -> RunningArm {
        let args = ["--hub", &self.url, "--code", code];
        RunningArm::start(&mut arm_command(folder, &args)).await
    }

    /// Joins with a code that the hub refuses, and returns what the arm said.
    pub async fn join_refused(&self, folder: &Path, code: &str) -> String {
        refusal(&polvo_arm(folder, &["--hub", &self.url, "--code", code]).await)
    }
}

/// `polvo arm`, connected to its hub. Dropped, it is killed.
pub struct RunningArm {
    pub child: Child,
    pub said: String,
    /// Stays open: the arm cannot print to a closed pipe.
    lines: Lines<BufReader<ChildStdout>>,
}

impl RunningArm {
    pub async fn start(command: &mut Command) -> Self {
        Self::start_until(command, "Connected to the hub").await
    }

    /// Starts it and reads what it prints up to `words`.
    pub async fn start_until(command: &mut Command, words: &str) -> Self {
        let command = command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.kill_on_drop(true).spawn().unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut said = String::new();
        while !said.contains(words) {
            match lines.next_line().await.unwrap() {
                Some(line) => said += &line,
                None => panic!("{said} {:?}", child.wait_with_output().await),
            }
        }
        Self { child, said, lines }
    }

    /// The next line that it prints.
    pub async fn says(&mut self) -> String {
        // Longer than the arm's longest wait between two tries.
        let line = timeout(Duration::from_secs(70), self.lines.next_line()).await;
        line.expect("the arm says nothing").unwrap().unwrap()
    }

    /// Waits until it stops by itself, and returns why it did.
    pub async fn stopped(self) -> String {
        refusal(&self.child.wait_with_output().await.unwrap())
    }
}

pub async fn polvo_arm(folder: &Path, args: &[&str]) -> Output {
    arm_command(folder, args).output().await.unwrap()
}

/// On a computer without Sandcrab, whatever is installed on this one.
pub fn arm_command(folder: &Path, args: &[&str]) -> Command {
    let mut command = arm_with_sandcrab(folder, args);
    command.env("HOME", folder);
    command.env_remove("SANDCRAB_HOME");
    command.env_remove("SANDCRAB_CRABD");
    command
}

pub fn arm_with_sandcrab(folder: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_polvo"));
    command.arg("arm").arg("--data-dir").arg(folder).args(args);
    command
}

pub fn refusal(output: &Output) -> String {
    assert!(!output.status.success(), "{output:?}");
    String::from_utf8_lossy(&output.stderr).to_string()
}

/// Lets time pass for a hub in this process.
pub async fn pass(seconds: u64) {
    // The hub first reads what has arrived, so that its wait starts now.
    tokio::time::sleep(Duration::from_millis(100)).await;
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(seconds)).await;
    tokio::time::resume();
    tokio::time::sleep(Duration::from_millis(100)).await;
}

/// The way from an arm to its hub, which a test can cut and open again at the same address.
pub struct Way {
    pub url: String,
    to: String,
    task: JoinHandle<()>,
}

impl Way {
    /// A new hub, and the way to it.
    pub async fn open() -> (Self, Hub) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let hub = Hub::start_behind(Some(&url)).await;
        let to = hub.url.trim_start_matches("http://").to_string();
        let task = tokio::spawn(carry(listener, to.clone()));
        (Self { url, to, task }, hub)
    }

    /// Ends every connection and takes no new one, as a hub that stops.
    pub async fn cut(&mut self) {
        self.task.abort();
        assert!((&mut self.task).await.unwrap_err().is_cancelled());
    }

    pub async fn restore(&mut self) {
        let address = self.url.trim_start_matches("http://");
        let listener = TcpListener::bind(address).await.unwrap();
        self.task = tokio::spawn(carry(listener, self.to.clone()));
    }
}

async fn carry(listener: TcpListener, hub: String) {
    let mut connections = JoinSet::new();
    loop {
        let (mut arm, _) = listener.accept().await.unwrap();
        let hub = hub.clone();
        connections.spawn(async move {
            let mut hub = TcpStream::connect(hub).await.unwrap();
            let _ = tokio::io::copy_bidirectional(&mut arm, &mut hub).await;
        });
    }
}
