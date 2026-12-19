use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use sandcrab_agent::engine::{EventKind, TurnOutcome};
use sandcrab_agent::llm::fake::{ScriptedLlm, reply, text};
use sandcrab_agent::ports::store::FileSessionStore;
use sandcrab_agent::{AgentBuilder, SessionOptions};
use tempfile::TempDir;

const SCOPE: &str = "polvo:s1:a1";
const TURN1_PROMPT: &str = "Remember secret code ZEBRA-742";
const TURN1_REPLY: &str = "Got it, stored ZEBRA-742.";
const TURN2_PROMPT: &str = "What was the secret code?";
const TURN2_REPLY: &str = "The secret code is ZEBRA-742.";

#[test]
fn two_process_disk_resume() {
    if let Ok(phase) = std::env::var("POLVO_DISK_RESUME_PHASE") {
        let store_dir = PathBuf::from(
            std::env::var("POLVO_DISK_RESUME_STORE_DIR").expect("store dir env var missing"),
        );
        let session_file = PathBuf::from(
            std::env::var("POLVO_DISK_RESUME_SESSION_FILE").expect("session file env var missing"),
        );
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        match phase.as_str() {
            "1" => rt.block_on(run_phase_1(store_dir, session_file)),
            "2" => rt.block_on(run_phase_2(store_dir, session_file)),
            other => panic!("unexpected phase: {other}"),
        }
        return;
    }

    let tmp = TempDir::new().expect("tempdir");
    let store_dir = tmp.path().join("sessions");
    let session_file = tmp.path().join("session_id.txt");
    let exe = std::env::current_exe().expect("current_exe");

    let out1 = Command::new(&exe)
        .args(["--exact", "two_process_disk_resume", "--nocapture"])
        .env("POLVO_DISK_RESUME_PHASE", "1")
        .env("POLVO_DISK_RESUME_STORE_DIR", &store_dir)
        .env("POLVO_DISK_RESUME_SESSION_FILE", &session_file)
        .output()
        .expect("spawn phase 1 process");
    assert!(
        out1.status.success(),
        "phase 1 failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out1.stdout),
        String::from_utf8_lossy(&out1.stderr)
    );

    let session_id = std::fs::read_to_string(&session_file)
        .expect("read session id from phase 1")
        .trim()
        .to_string();
    assert!(!session_id.is_empty(), "phase 1 wrote empty session id");

    let out2 = Command::new(&exe)
        .args(["--exact", "two_process_disk_resume", "--nocapture"])
        .env("POLVO_DISK_RESUME_PHASE", "2")
        .env("POLVO_DISK_RESUME_STORE_DIR", &store_dir)
        .env("POLVO_DISK_RESUME_SESSION_FILE", &session_file)
        .output()
        .expect("spawn phase 2 process");
    assert!(
        out2.status.success(),
        "phase 2 failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out2.stdout),
        String::from_utf8_lossy(&out2.stderr)
    );
}

async fn run_phase_1(store_dir: PathBuf, session_file: PathBuf) {
    let model = Arc::new(ScriptedLlm::new(vec![reply(
        vec![text(TURN1_REPLY)],
        "end_turn",
    )]));
    let store = Arc::new(FileSessionStore::new(store_dir));
    let agent = AgentBuilder::new(model)
        .system("You are a test assistant.")
        .without_tools()
        .session_store(store)
        .build()
        .expect("build agent phase 1");

    let (handle, mut events) = agent
        .start(SessionOptions::new().scope(SCOPE))
        .await
        .expect("start session phase 1");
    let session_id = handle.session().to_string();
    handle.prompt(TURN1_PROMPT).expect("send turn 1 prompt");

    let mut finished = false;
    let mut closed = false;
    tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(ev) = events.recv().await {
            match ev.kind {
                EventKind::TurnFinished { outcome, .. } => {
                    assert_eq!(outcome, TurnOutcome::Done);
                    finished = true;
                    handle.close().expect("close phase 1");
                }
                EventKind::Closed { .. } => {
                    closed = true;
                    break;
                }
                _ => {}
            }
        }
    })
    .await
    .expect("phase 1 timed out");

    assert!(finished, "phase 1 did not emit TurnFinished");
    assert!(closed, "phase 1 did not emit Closed");
    std::fs::write(&session_file, session_id).expect("write session id");
}

async fn run_phase_2(store_dir: PathBuf, session_file: PathBuf) {
    let session_id = std::fs::read_to_string(&session_file)
        .expect("read session id")
        .trim()
        .to_string();

    let model = Arc::new(ScriptedLlm::new(vec![reply(
        vec![text(TURN2_REPLY)],
        "end_turn",
    )]));
    let store = Arc::new(FileSessionStore::new(store_dir));
    let agent = AgentBuilder::new(model.clone())
        .system("You are a test assistant.")
        .without_tools()
        .session_store(store)
        .build()
        .expect("build agent phase 2");

    let (handle, mut events) = agent
        .resume(
            &session_id,
            SessionOptions::new()
                .scope(SCOPE)
                .authorize_resume(&session_id),
        )
        .await
        .expect("resume session phase 2");
    assert_eq!(handle.session(), session_id);

    handle.prompt(TURN2_PROMPT).expect("send turn 2 prompt");

    let mut finished = false;
    let mut closed = false;
    let mut reply_text = String::new();
    tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(ev) = events.recv().await {
            match ev.kind {
                EventKind::TextDelta { text } => reply_text.push_str(&text),
                EventKind::TurnFinished { outcome, .. } => {
                    assert_eq!(outcome, TurnOutcome::Done);
                    finished = true;
                    handle.close().expect("close phase 2");
                }
                EventKind::Closed { .. } => {
                    closed = true;
                    break;
                }
                _ => {}
            }
        }
    })
    .await
    .expect("phase 2 timed out");

    assert!(finished, "phase 2 did not emit TurnFinished");
    assert!(closed, "phase 2 did not emit Closed");
    assert!(
        reply_text.contains("ZEBRA-742"),
        "unexpected reply: {reply_text}"
    );

    let requests = model.requests();
    assert_eq!(requests.len(), 1, "expected 1 model request in phase 2");
    let serialized = serde_json::to_string(&requests[0]).expect("serialize turn 2 request");
    assert!(
        serialized.contains(TURN1_PROMPT),
        "turn 2 request missing turn 1 user prompt: {serialized}"
    );
    assert!(
        serialized.contains(TURN1_REPLY),
        "turn 2 request missing turn 1 assistant reply: {serialized}"
    );
    assert!(
        serialized.contains(TURN2_PROMPT),
        "turn 2 request missing turn 2 user prompt: {serialized}"
    );
}
