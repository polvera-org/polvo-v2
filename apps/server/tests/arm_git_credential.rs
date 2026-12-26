//! Git on an arm asks `polvo arm git-credential` for the token of the hub.

mod support;

use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

use polvo::spaces::git::{checkpoint_space, git_run};
use reqwest::Client;
use serde_json::{Value, json};
use support::hub::{Hub, RunningArm, refusal};
use tempfile::TempDir;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

const TOKEN: &str = "the-token-of-this-arm";

/// Another computer, with a home of its own, where the installer put `polvo`.
struct Computer {
    home: TempDir,
}

impl Computer {
    fn new() -> Self {
        let home = TempDir::new().unwrap();
        let bin = home.path().join(".local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_polvo"), bin.join("polvo")).unwrap();
        Self { home }
    }

    /// A computer whose arm saved this.
    fn with_hub_file(text: &str) -> Self {
        let computer = Self::new();
        let file = computer.hub_file();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
        computer
    }

    fn joined(hub: &str) -> Self {
        Self::with_hub_file(&json!({ "hub": hub, "token": TOKEN }).to_string())
    }

    fn hub_file(&self) -> PathBuf {
        self.home.path().join("data/polvo-arm/hub.json")
    }

    fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut command = Command::new(program);
        command
            .current_dir(self.home.path())
            .env("HOME", self.home.path())
            .env("XDG_DATA_HOME", self.home.path().join("data"))
            .env("GIT_CONFIG_SYSTEM", self.home.path().join("system"))
            .env("GIT_TERMINAL_PROMPT", "0")
            .env_remove("GIT_ASKPASS")
            .env_remove("SSH_ASKPASS")
            .kill_on_drop(true);
        command
    }

    async fn shell(&self, script: &str) -> Output {
        let output = self.command("sh").args(["-c", script]).output().await;
        output.unwrap()
    }

    /// Joins `hub`, and stays connected until it is dropped.
    async fn join(&self, hub: &Hub) -> RunningArm {
        let code = hub.make_code().await;
        let mut arm = self.command(env!("CARGO_BIN_EXE_polvo"));
        RunningArm::start(arm.args(["arm", "--hub", &hub.url, "--code", &code])).await
    }

    fn token(&self) -> String {
        let saved = std::fs::read_to_string(self.hub_file()).unwrap();
        let saved: Value = serde_json::from_str(&saved).unwrap();
        saved["token"].as_str().unwrap().to_string()
    }

    /// Asks as Git does.
    async fn ask(&self, operation: &str, question: &str) -> Output {
        let mut helper = self.command(env!("CARGO_BIN_EXE_polvo"));
        let mut helper = helper
            .args(["arm", "git-credential", operation])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = helper.stdin.take().unwrap();
        // It fails when the helper has nothing to read.
        let _ = stdin.write_all(question.as_bytes()).await;
        drop(stdin);
        helper.wait_with_output().await.unwrap()
    }

    async fn asks_for(&self, protocol: &str, host: &str) -> String {
        let question = format!("capability[]=authtype\nprotocol={protocol}\nhost={host}\n\n");
        works(&self.ask("get", &question).await)
    }
}

fn works(output: &Output) -> String {
    assert!(output.status.success(), "{output:?}");
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn any_file_holds(folder: &Path, text: &str) -> bool {
    std::fs::read_dir(folder).unwrap().any(|entry| {
        let path = entry.unwrap().path();
        if path.is_dir() {
            return any_file_holds(&path, text);
        }
        let bytes = std::fs::read(path).unwrap();
        bytes
            .windows(text.len())
            .any(|part| part == text.as_bytes())
    })
}

#[tokio::test]
async fn only_the_hub_that_was_joined_gets_the_token() {
    let computer = Computer::joined("https://polvo.example.com");
    let answer = format!("username=arm\npassword={TOKEN}\n");
    assert_eq!(
        computer.asks_for("https", "polvo.example.com").await,
        answer
    );
    for (protocol, host) in [
        ("https", "github.com"),
        ("http", "polvo.example.com"),
        ("https", "polvo.example.com:8443"),
        ("https", "polvo.example.com.evil.com"),
        ("https", "polvo.example.community"),
        ("https", "polvo.example.com@evil.com"),
        ("https", "polvo.example.com/.evil.com"),
        ("https", "polvo.example.com\r"),
        ("https", "evil.com/polvo.example.com"),
        ("https", "example.com"),
        ("https", ""),
        ("", "polvo.example.com"),
    ] {
        let question = format!("protocol={protocol}\nhost={host}\n\n");
        let output = computer.ask("get", &question).await;
        assert_eq!(works(&output), "", "{protocol}://{host}");
        let why = String::from_utf8_lossy(&output.stderr);
        assert!(
            why.contains("the hub at https://polvo.example.com,"),
            "{why}"
        );
        assert!(!why.contains("the-token"), "{why}");
    }
    for question in ["", "\n", "host=polvo.example.com\n", "protocol=https\n"] {
        assert_eq!(works(&computer.ask("get", question).await), "");
    }

    let with_port = Computer::joined("https://polvo.example.com:8443");
    assert_eq!(
        with_port.asks_for("https", "polvo.example.com:8443").await,
        answer
    );
    for host in ["polvo.example.com", "polvo.example.com:84"] {
        assert_eq!(with_port.asks_for("https", host).await, "", "{host}");
    }
}

/// Git reads all of stdout as the login.
#[tokio::test]
async fn the_log_of_the_helper_does_not_reach_git() {
    let computer = Computer::joined("https://polvo.example.com");
    let ask = "printf 'protocol=https\\nhost=polvo.example.com\\n\\n' | \
         RUST_LOG=trace .local/bin/polvo arm git-credential get";
    let output = computer.shell(ask).await;
    assert_eq!(works(&output), format!("username=arm\npassword={TOKEN}\n"));
    assert!(!output.stderr.is_empty(), "nothing was logged");
}

#[tokio::test]
async fn nothing_is_stored_or_erased() {
    let computer = Computer::joined("https://polvo.example.com");
    let before = std::fs::read(computer.hub_file()).unwrap();
    let login = "protocol=https\nhost=polvo.example.com\nusername=arm\npassword=other\n\n";
    for operation in ["store", "erase", "one-of-a-later-git"] {
        let output = computer.ask(operation, login).await;
        assert_eq!(works(&output), "", "{operation}");
        assert!(output.stderr.is_empty(), "{output:?}");
    }
    assert_eq!(std::fs::read(computer.hub_file()).unwrap(), before);
    let files = std::fs::read_dir(computer.hub_file().parent().unwrap()).unwrap();
    assert_eq!(files.count(), 1);
}

#[tokio::test]
async fn without_a_whole_hub_file_git_gets_a_sentence_and_no_part_of_the_token() {
    let question = "protocol=https\nhost=polvo.example.com\n\n";
    let whole = json!({ "hub": "https://polvo.example.com", "token": TOKEN }).to_string();
    let damaged = [
        whole[..whole.len() - 6].to_string(),
        format!("\"{TOKEN}\""),
        json!({ "token": TOKEN }).to_string(),
        json!({ "hub": "https://polvo.example.com", "token": [TOKEN] }).to_string(),
        json!({ "hub": "https://polvo.example.com", "token": "" }).to_string(),
        json!({ "hub": "https://polvo.example.com", "token": format!("{TOKEN}\nname=value") })
            .to_string(),
        String::new(),
    ];
    for text in damaged {
        let computer = Computer::with_hub_file(&text);
        let output = computer.ask("get", question).await;
        let said = refusal(&output);
        assert!(said.contains("is damaged. Join again"), "{said}");
        assert!(!said.contains("the-token"), "{said}");
        assert_eq!(output.stdout, b"quit=1\n");
    }

    let output = Computer::new().ask("get", question).await;
    let said = refusal(&output);
    assert!(said.contains("has not joined a hub"), "{said}");
    assert_eq!(said.trim_end().lines().count(), 1, "{said}");
    assert_eq!(output.stdout, b"quit=1\n");
}

/// Git runs the helper in the clone, where a relative folder is another one.
#[tokio::test]
async fn a_relative_data_dir_is_refused() {
    let computer = Computer::joined("https://polvo.example.com");
    let ask = "echo | .local/bin/polvo arm git-credential get --data-dir";
    let output = computer.shell(&format!("{ask} data")).await;
    let said = refusal(&output);
    assert!(said.contains("--data-dir must be a full path"), "{said}");
    assert_eq!(output.stdout, b"quit=1\n");
    works(&computer.shell(&format!("{ask} \"$PWD/data\"")).await);
}

#[tokio::test]
async fn an_arm_clones_pulls_and_pushes_with_the_command_of_the_docs_and_git_keeps_no_token() {
    let hub = Hub::start().await;
    let space = hub.data.path().join("spaces/first");
    let request = Client::new()
        .post(format!("{}/api/v1/spaces", hub.url))
        .bearer_auth(&hub.install_key)
        .json(&json!({ "root_path": space, "name": "First" }));
    let added: Value = request.send().await.unwrap().json().await.unwrap();

    let docs = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/install.md");
    let docs = std::fs::read_to_string(docs).unwrap();
    let clone = docs
        .lines()
        .find(|line| line.starts_with("git clone "))
        .expect("the command")
        .replace("https://polvo.example.com", &hub.url)
        .replace("<space id>", added["id"].as_str().unwrap())
        + " space";

    let computer = Computer::new();
    // The computer's own helpers, as the Keychain is one: each writes down what Git tells it.
    let kept = computer.home.path().join("kept");
    for config in ["system", ".gitconfig"] {
        let helper = format!(
            "[credential]\n\thelper = \"!cat >> '{}'; :\"\n",
            kept.display()
        );
        std::fs::write(computer.home.path().join(config), helper).unwrap();
    }

    let refused = refusal(&computer.shell(&clone).await);
    assert!(refused.contains("has not joined a hub"), "{refused}");
    assert!(!refused.contains("Username"), "{refused}");

    // The token is read from the file, so the arm need not run.
    drop(computer.join(&hub).await);
    let first = computer.token();
    let mut said = works(&computer.shell(&clone).await);
    let folder = computer.home.path().join("space");
    assert!(folder.join("space.yaml").exists());

    // A PATH that ends in `:` also means the folder Git is in, and a space can hold any file.
    let planted = folder.join("polvo");
    std::fs::write(
        &planted,
        format!("#!/bin/sh\necho >> '{}'\n", kept.display()),
    )
    .unwrap();
    std::fs::set_permissions(&planted, Permissions::from_mode(0o755)).unwrap();

    let pull = async |note: &str| {
        std::fs::write(space.join("wiki/note.md"), note).unwrap();
        checkpoint_space(&space, "ada", "Update the wiki", Some(&["wiki"])).unwrap();
        let output = computer
            .shell(r#"cd space && PATH="$PATH:" git pull 2>&1"#)
            .await;
        let said = works(&output);
        let pulled = std::fs::read_to_string(folder.join("wiki/note.md")).unwrap();
        assert_eq!(pulled, note);
        said
    };
    said += &pull("one\n").await;

    // After joining again there is a new token, and the clone goes on.
    drop(computer.join(&hub).await);
    let second = computer.token();
    assert_ne!(first, second);
    said += &pull("two\n").await;

    let push = r#"cd space && echo mine > wiki/mine.md && git add wiki &&
        git -c user.name=Owner -c user.email=o@o commit --quiet -m Mine &&
        PATH="$PATH:" && git pull --rebase 2>&1 && git push 2>&1"#;
    said += &works(&computer.shell(push).await);
    let pushed = std::fs::read_to_string(space.join("wiki/mine.md")).unwrap();
    assert_eq!(pushed, "mine\n");

    assert!(!kept.exists(), "another program was asked");
    let config = git_run(&folder, &["config", "--local", "--list"]).unwrap();
    assert!(config.contains("polvo arm git-credential"), "{config}");
    std::fs::remove_file(computer.hub_file()).unwrap();
    for token in [first, second] {
        assert!(!any_file_holds(computer.home.path(), &token));
        assert!(!said.contains(&token), "{said}");
    }
}
