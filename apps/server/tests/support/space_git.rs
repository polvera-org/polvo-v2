//! A hub with a space, and another computer whose `git` has the token of an arm.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Output;

use polvo::spaces::git::{checkpoint_space, git_run};
use reqwest::{Client, StatusCode, header};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::process::Command;

use super::hub::Hub;

/// A hub with a space, and a computer that is an arm of it.
pub struct Setup {
    pub hub: Hub,
    pub space: PathBuf,
    pub space_id: String,
    pub token: String,
    pub arm: Computer,
}

impl Setup {
    pub async fn new() -> Self {
        Self::on(Hub::start().await).await
    }

    pub async fn on(hub: Hub) -> Self {
        let space = hub.data.path().join("spaces/first");
        let space_id = add_space(&hub.url, &hub.install_key, &space).await;
        let token = hub.token().await;
        let arm = Computer::new(&token);
        Self {
            hub,
            space,
            space_id,
            token,
            arm,
        }
    }

    pub fn address(&self) -> String {
        format!("{}/git/{}", self.hub.url, self.space_id)
    }

    pub async fn clone(&self) -> PathBuf {
        let folder = self.arm.home.path().join("clone");
        works(&self.arm.git(&["clone", &self.address(), "clone"]).await);
        folder
    }

    /// What a turn does with the wiki when it has ended.
    pub fn end_turn(&self) {
        checkpoint_space(&self.space, "ada", "Update the wiki", Some(&["wiki"])).unwrap();
    }

    pub fn commit(&self) -> String {
        git_run(&self.space, &["rev-parse", "HEAD"]).unwrap()
    }

    /// A branch with a commit that `main` does not hold, and a tag of `main`.
    pub fn hide_a_branch_and_a_tag(&self) -> String {
        let space = &self.space;
        let who = ["-c", "user.name=a", "-c", "user.email=a@a"];
        let tag = ["tag", "-a", "by-hand", "-m", "words of the tag"];
        git_run(space, &[&who[..], &tag].concat()).unwrap();
        git_run(space, &["checkout", "-b", "other"]).unwrap();
        std::fs::write(space.join("wiki/hidden.md"), "hidden\n").unwrap();
        self.end_turn();
        let hidden = self.commit().trim().to_string();
        git_run(space, &["checkout", "main"]).unwrap();
        hidden
    }

    /// The commands that run in the space now: Git and what it started.
    pub fn running_git(&self) -> Vec<String> {
        let space = self.space.canonicalize().unwrap();
        std::fs::read_dir("/proc")
            .unwrap()
            .map(|process| process.unwrap().path())
            .filter(|process| {
                std::fs::read_link(process.join("cwd")).is_ok_and(|cwd| cwd.starts_with(&space))
            })
            .filter_map(|process| std::fs::read_to_string(process.join("cmdline")).ok())
            .map(|command| command.replace('\0', " "))
            .collect()
    }

    /// Asks for commits without the checks that `git` makes before it asks.
    pub async fn ask_with(&self, lines: &[String]) -> Vec<u8> {
        let request = Client::new()
            .post(format!("{}/git-upload-pack", self.address()))
            .header(header::AUTHORIZATION, basic(&self.token))
            .body(request_for(lines));
        let answer = request.send().await.unwrap();
        answer.bytes().await.unwrap().to_vec()
    }

    /// Sends the start of a request that the test then goes on with as it wants.
    pub async fn open(&self, request_line: &str, headers: &str) -> TcpStream {
        let address = self.hub.url.strip_prefix("http://").unwrap();
        let mut stream = TcpStream::connect(address).await.unwrap();
        let login = basic(&self.token);
        let head = format!(
            "{request_line} HTTP/1.1\r\nHost: {address}\r\nAuthorization: {login}\r\n{headers}\r\n"
        );
        stream.write_all(head.as_bytes()).await.unwrap();
        stream
    }

    /// Asks for all of `main`, and leaves the answer unread.
    pub async fn ask_for_main(&self) -> TcpStream {
        // `git` asks for no progress when nobody watches it.
        let want = format!("want {} side-band-64k no-progress", self.commit().trim());
        let body = request_for(&[want]);
        let line = format!("POST /git/{}/git-upload-pack", self.space_id);
        let length = format!("Content-Length: {}\r\n", body.len());
        let mut stream = self.open(&line, &length).await;
        stream.write_all(body.as_bytes()).await.unwrap();
        stream
    }

    /// More than the buffers between Git and a client hold.
    pub fn add_a_large_note(&self) {
        let noise = vec![b'a'; 24 * 1024 * 1024];
        git_run(&self.space, &["config", "core.compression", "0"]).unwrap();
        std::fs::write(self.space.join("wiki/large.bin"), noise).unwrap();
        self.end_turn();
    }
}

/// Another computer, with a home of its own and a script that gives its `git` the token.
pub struct Computer {
    pub home: TempDir,
    pub token: String,
}

impl Computer {
    pub fn new(token: &str) -> Self {
        let home = TempDir::new().unwrap();
        let script = home.path().join("askpass");
        write_program(&script, "echo \"$TOKEN\"");
        let token = token.to_string();
        Self { home, token }
    }

    pub async fn git(&self, args: &[&str]) -> Output {
        self.git_in(self.home.path(), args).await
    }

    pub async fn git_in(&self, folder: &Path, args: &[&str]) -> Output {
        Command::new("git")
            .current_dir(folder)
            .args(args)
            .env("HOME", self.home.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "Owner")
            .env("GIT_AUTHOR_EMAIL", "o@o")
            .env("GIT_COMMITTER_NAME", "Owner")
            .env("GIT_COMMITTER_EMAIL", "o@o")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_ASKPASS", self.home.path().join("askpass"))
            .env("TOKEN", &self.token)
            .kill_on_drop(true)
            .output()
            .await
            .unwrap()
    }
}

pub fn write_program(path: &Path, line: &str) {
    std::fs::write(path, format!("#!/bin/sh\n{line}\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn request_for(lines: &[String]) -> String {
    let lines = lines
        .iter()
        .map(|line| format!("{:04x}{line}\n", line.len() + 5));
    format!("{}00000009done\n", lines.collect::<String>())
}

pub fn has_a_pack(answer: &[u8]) -> bool {
    answer.windows(4).any(|part| part == b"PACK")
}

pub async fn add_space(hub: &str, key: &str, folder: &Path) -> String {
    let request = Client::new()
        .post(format!("{hub}/api/v1/spaces"))
        .bearer_auth(key)
        .json(&json!({ "root_path": folder, "name": "First" }));
    let space: Value = request.send().await.unwrap().json().await.unwrap();
    space["id"].as_str().expect("a space").to_string()
}

pub fn works(output: &Output) -> String {
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
    String::from_utf8_lossy(&output.stdout).to_string()
}

pub fn fails(output: &Output) -> String {
    assert!(!output.status.success(), "{output:?}");
    String::from_utf8_lossy(&output.stderr).to_string()
}

pub fn basic(password: &str) -> String {
    use base64::Engine;
    let pair = format!("arm:{password}");
    let encoded = base64::prelude::BASE64_STANDARD.encode(pair);
    format!("Basic {encoded}")
}

/// Status, the header that makes `git` ask for a password, and the body.
pub async fn answer(request: reqwest::RequestBuilder) -> (StatusCode, Option<String>, String) {
    let response = request.send().await.unwrap();
    let ask = response.headers().get(header::WWW_AUTHENTICATE);
    let ask = ask.map(|value| value.to_str().unwrap().to_string());
    (response.status(), ask, response.text().await.unwrap())
}
