mod support;

use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader, Lines};
use tokio::process::{Child, ChildStdout};

fn polvo_bin() -> &'static str {
    env!("CARGO_BIN_EXE_polvo")
}

#[test]
fn help_describes_live_default_and_optional_serve() {
    let output = Command::new(polvo_bin())
        .arg("--help")
        .output()
        .expect("run polvo --help");
    assert!(output.status.success(), "polvo --help failed");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("live"),
        "help should mention the live runtime:\n{stdout}"
    );
    assert!(
        stdout.contains("[default: live]") || stdout.contains("default: live"),
        "help should show live as the default runtime:\n{stdout}"
    );
}

#[test]
fn rejects_unknown_runtime() {
    let output = Command::new(polvo_bin())
        .args(["--runtime", "mock"])
        .output()
        .expect("run polvo --runtime mock");
    assert!(!output.status.success());
}

/// Every SSH connection to a workbench takes some of them.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn the_server_and_an_arm_may_open_more_files_than_a_system_gives_at_first() {
    let data = tempfile::TempDir::new().unwrap();
    let start = |limit: &str, command: &str| {
        let script = format!("ulimit {limit}; exec \"$0\" {command} --data-dir \"$1\"");
        let mut polvo = tokio::process::Command::new("sh");
        polvo.args(["-c", &script, polvo_bin()]).arg(data.path());
        polvo
    };
    let soft_limit = |polvo: &Child| {
        let limits = format!("/proc/{}/limits", polvo.id().unwrap());
        let all = std::fs::read_to_string(limits).unwrap();
        let line = all.lines().find(|line| line.starts_with("Max open files"));
        line.unwrap().split_whitespace().nth(3).unwrap().to_string()
    };
    // The shell has the limit too, before Polvo runs: a server that listens has set its own.
    for (limit, most) in [
        ("-Sn 256", "10240"),
        ("-Sn 20000", "20000"),
        ("-n 512", "512"),
    ] {
        let serve = |port| {
            let command = format!("serve --no-open --runtime scripted --port {port}");
            start(limit, &command)
        };
        let (mut polvo, _, _output) = listening(serve).await;
        assert_eq!(soft_limit(&polvo), most, "{limit}");
        polvo.kill().await.unwrap();
    }

    // Nobody answers there, so the arm tries again until it is killed.
    let arm = "arm --hub http://127.0.0.1:1 --code none";
    let mut polvo = start("-Sn 256", arm)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut soft = String::new();
    for _ in 0..200 {
        soft = soft_limit(&polvo);
        if soft == "10240" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(soft, "10240", "the arm");
    polvo.kill().await.unwrap();
}

/// A server of this test that listens, its port, and its output, which has to stay open for it.
/// An answer on the port would not show that: after the port was chosen, another test's server
/// may have taken it, and answers before this one has written its key.
async fn listening(
    serve: impl Fn(u16) -> tokio::process::Command,
) -> (Child, u16, Lines<BufReader<ChildStdout>>) {
    for _ in 0..5 {
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        // Its errors show in the output of the test, so a server that does not start says why.
        let mut server = serve(port)
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let mut output = BufReader::new(server.stdout.take().unwrap()).lines();
        let listens = async {
            while let Some(line) = output.next_line().await.unwrap() {
                if line.starts_with("Polvo server listening") {
                    return true;
                }
            }
            // It ended: the port was taken, or it says why.
            false
        };
        let listens = tokio::time::timeout(Duration::from_secs(20), listens).await;
        if listens.expect("the server starts within 20 s") {
            return (server, port, output);
        }
    }
    panic!("the server did not start");
}

#[tokio::test]
async fn ctrl_c_stops_the_server_while_a_page_follows_a_space() {
    let data = tempfile::TempDir::new().unwrap();
    let serve = |port: u16| {
        let mut server = tokio::process::Command::new(polvo_bin());
        server
            .args(["serve", "--no-open", "--runtime", "scripted"])
            .args(["--dev-space", "demo", "--port", &port.to_string()])
            .arg("--data-dir")
            .arg(data.path());
        server
    };
    let (mut server, port, _output) = listening(serve).await;
    let key = std::fs::read_to_string(data.path().join("install.key")).unwrap();
    let spaces = format!("http://127.0.0.1:{port}/api/v1/spaces");
    let get = |url: String| {
        reqwest::Client::new()
            .get(url)
            .bearer_auth(key.trim())
            .send()
    };
    let listed: Value = get(spaces.clone()).await.unwrap().json().await.unwrap();
    let space_id = listed["spaces"][0]["id"].as_str().unwrap();
    let stream = get(format!("{spaces}/{space_id}/events")).await.unwrap();
    assert!(stream.status().is_success());

    let pid = server.id().unwrap().to_string();
    assert!(
        Command::new("kill")
            .args(["-INT", &pid])
            .status()
            .unwrap()
            .success()
    );
    let stopped = tokio::time::timeout(Duration::from_secs(5), server.wait()).await;
    assert!(
        stopped
            .expect("the server stops within 5 s")
            .unwrap()
            .success()
    );
}
