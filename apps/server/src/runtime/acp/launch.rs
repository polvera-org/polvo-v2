use std::path::Path;

use crate::spaces::schema::{load_and_validate_space, normalize_harness};
use crate::types::{AgentId, SpaceId};
pub fn agent_harness(space_root: &Path, space_id: &SpaceId, agent_id: &AgentId) -> String {
    let Ok(loaded) = load_and_validate_space(space_root, space_id) else {
        return "crab".to_string();
    };
    loaded
        .agents
        .into_iter()
        .find(|a| a.id == *agent_id)
        .map(|a| normalize_harness(&a.harness))
        .unwrap_or_else(|| "crab".to_string())
}

pub fn vendor_model(harness: &str, model: &str) -> String {
    let trimmed = model.trim();
    match harness {
        "claude" if is_claude_model(trimmed) => trimmed.to_string(),
        "claude" => "claude-sonnet-5-6".to_string(),
        "antigravity" if is_antigravity_model(trimmed) => trimmed.to_string(),
        "antigravity" => "gemini-4-neon".to_string(),
        _ => trimmed.to_string(),
    }
}

fn is_claude_model(model: &str) -> bool {
    matches!(
        model,
        "claude-sonnet-5-6"
            | "claude-opus-5-6"
            // No longer offered, but agents that have them keep them.
            | "claude-sonnet-5-5"
            | "claude-opus-5-5"
            | "claude-fable-5-2"
            | "claude-haiku-5-5"
            | "sonnet"
            | "opus"
            | "fable"
            | "haiku"
    )
}

fn is_antigravity_model(model: &str) -> bool {
    matches!(
        model,
        "gemini-4-neon"
            | "gemini-4-carbon"
            | "gemini-helium"
            | "gemini-4-hydrogen"
            | "claude-sonnet-5-5"
            | "claude-opus-5-5"
    )
}

pub fn guest_argv(harness: &str) -> Option<Vec<String>> {
    match harness {
        "claude" => Some(vec![
            crate::vendor::GUEST_NODE.to_string(),
            crate::vendor::GUEST_ACP_ADAPTER.to_string(),
        ]),
        "antigravity" => Some(vec![
            crate::vendor::GUEST_AGY.to_string(),
            "acp".to_string(),
            "--gemini-dir".to_string(),
            "/auth/antigravity".to_string(),
        ]),
        _ => None,
    }
}
