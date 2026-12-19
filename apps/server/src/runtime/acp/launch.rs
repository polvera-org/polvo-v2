use std::path::Path;

use crate::spaces::schema::load_and_validate_space;

pub fn agent_harness(space_root: &Path, space_id: &str, agent_id: &str) -> String {
    let Ok(loaded) = load_and_validate_space(space_root, space_id) else {
        return "crab".to_string();
    };
    loaded
        .agents
        .into_iter()
        .find(|a| a.id == agent_id)
        .map(|a| normalize_harness(&a.harness))
        .unwrap_or_else(|| "crab".to_string())
}

pub fn normalize_harness(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "claude" | "claude-code" | "claude_code" => "claude".to_string(),
        "antigravity" | "agy" | "google" => "antigravity".to_string(),
        _ => "crab".to_string(),
    }
}

pub fn guest_argv(harness: &str) -> Option<Vec<String>> {
    match harness {
        "claude" => Some(vec![
            "node".to_string(),
            "/opt/polvo/claude-agent-acp/dist/index.js".to_string(),
        ]),
        "antigravity" => Some(vec![
            "agy".to_string(),
            "acp".to_string(),
            "--gemini-dir".to_string(),
            "/home/sandcrab/.gemini".to_string(),
        ]),
        _ => None,
    }
}
