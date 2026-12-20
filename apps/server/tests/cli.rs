mod support;

use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::Value;
use support::wait_until;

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

#[tokio::test]
async fn ctrl_c_stops_the_server_while_a_page_follows_a_space() {
    let data = tempfile::TempDir::new().unwrap();
    let free = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = free.local_addr().unwrap().port();
    drop(free);
    let mut server = Command::new(polvo_bin())
        .args(["serve", "--no-open", "--runtime", "scripted"])
        .args(["--dev-space", "demo", "--port", &port.to_string()])
        .arg("--data-dir")
        .arg(data.path())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    wait_until(Duration::from_secs(20), || {
        std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()
    })
    .await;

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

    let pid = server.id().to_string();
    assert!(
        Command::new("kill")
            .args(["-INT", &pid])
            .status()
            .unwrap()
            .success()
    );
    let mut stopped = None;
    for _ in 0..100 {
        stopped = server.try_wait().unwrap();
        if stopped.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    if stopped.is_none() {
        server.kill().unwrap();
        server.wait().unwrap();
    }
    assert!(stopped.expect("the server stops within 5 s").success());
}
