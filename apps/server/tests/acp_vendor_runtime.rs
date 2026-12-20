use std::path::PathBuf;

use polvo::runtime::acp::{
    guest_argv, parse_frame, run_host_command_turn, text_from_update, vendor_model,
};
use polvo::spaces::schema::normalize_harness;
use serde_json::json;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn parse_frame_reads_request_and_update() {
    let req = parse_frame(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#).unwrap();
    assert_eq!(req.method.as_deref(), Some("initialize"));
    let update = json!({
        "sessionId": "s1",
        "update": {
            "sessionUpdate": "agent_message_chunk",
            "content": { "type": "text", "text": "hello" }
        }
    });
    assert_eq!(text_from_update(&update).as_deref(), Some("hello"));
}

#[test]
fn guest_argv_uses_pinned_payload_paths() {
    let claude = guest_argv("claude").unwrap();
    assert_eq!(claude[0], "/usr/local/bin/node");
    assert!(claude[1].contains("claude-agent-acp"));
    let agy = guest_argv("antigravity").unwrap();
    assert_eq!(agy[0], "/opt/polvo/bin/agy");
    assert!(agy.contains(&"--gemini-dir".to_string()));
}

#[test]
fn vendor_models_fall_back_when_the_agent_still_has_a_crab_model() {
    assert_eq!(
        vendor_model("claude", "subq-savant-latest"),
        "claude-sonnet-5-5"
    );
    assert_eq!(vendor_model("claude", "claude-opus-5-5"), "claude-opus-5-5");
    assert_eq!(vendor_model("antigravity", "GPT-5.4"), "gemini-4-neon");
}

#[test]
fn harness_aliases_normalize() {
    assert_eq!(normalize_harness("Claude-Code"), "claude");
    assert_eq!(normalize_harness("agy"), "antigravity");
    assert_eq!(normalize_harness("crab"), "crab");
    assert_eq!(normalize_harness(""), "crab");
}

#[tokio::test]
async fn fake_acp_process_completes_a_turn() {
    let script = fixture("fake_acp.py");
    let argv = vec!["python3".to_string(), script.to_string_lossy().to_string()];
    let (_child, result) =
        run_host_command_turn(&argv, ".", "system", "ping", None, None, &json!([]))
            .await
            .expect("fake ACP turn");
    assert_eq!(result.session_id, "sess_fake");
    assert_eq!(result.text, "ACP: ping");
    assert_eq!(result.stop_reason, "end_turn");
}

#[tokio::test]
async fn broken_acp_process_fails_the_turn() {
    let script = fixture("broken_acp.py");
    let argv = vec!["python3".to_string(), script.to_string_lossy().to_string()];
    let err = run_host_command_turn(&argv, ".", "system", "ping", None, None, &json!([]))
        .await
        .expect_err("broken ACP should fail");
    let message = err.to_string();
    assert!(
        message.contains("ACP") || message.contains("closed") || message.contains("EOF"),
        "unexpected error: {message}"
    );
}

#[test]
fn oversized_acp_frame_is_rejected() {
    let huge = "x".repeat(1_048_577);
    assert!(parse_frame(&huge).is_err());
}
