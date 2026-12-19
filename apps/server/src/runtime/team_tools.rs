use std::path::Path;

use serde_json::{Value, json};

use crate::runtime::tools::{ScopedToolExtras, ScopedToolOutcome};
use crate::spaces::create_agent::{
    caller_is_main_agent, create_specialist_agent, inspect_team_capabilities,
};
use crate::types::CreateAgentRequest;

pub fn handle_list_agents(space_id: &str, space_root: &Path, agent_id: &str) -> ScopedToolOutcome {
    if !caller_is_main_agent(space_root, space_id, agent_id) {
        return refuse_non_main("list_agents");
    }
    match inspect_team_capabilities(space_root, space_id) {
        Ok(caps) => ScopedToolOutcome {
            is_error: false,
            output: json!({
                "ok": true,
                "main_agent_id": caps.main_agent_id,
                "default_model": caps.default_model,
                "agents": caps.agents
            }),
        },
        Err(e) => err_out("inspect_failed", &e.to_string()),
    }
}

pub fn handle_create_agent(
    space_id: &str,
    space_root: &Path,
    agent_id: &str,
    input: &Value,
    extras: ScopedToolExtras<'_>,
) -> ScopedToolOutcome {
    if !caller_is_main_agent(space_root, space_id, agent_id) {
        return refuse_non_main("create_agent");
    }

    let req = match parse_create_request(input) {
        Ok(req) => req,
        Err(message) => return err_out("invalid_create_agent", &message),
    };

    match create_specialist_agent(space_root, space_id, agent_id, &req, extras.storage) {
        Ok(outcome) => ScopedToolOutcome {
            is_error: false,
            output: json!({
                "ok": true,
                "outcome": if outcome.created { "created" } else { "existing" },
                "created": outcome.created,
                "delegated_from": outcome.delegated_from,
                "checkpoint": outcome.checkpoint,
                "agent": outcome.agent
            }),
        },
        Err(e) => err_out("create_agent_failed", &e.to_string()),
    }
}

fn parse_create_request(input: &Value) -> Result<CreateAgentRequest, String> {
    let name = input
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if name.is_empty() {
        return Err("name is required to create an agent".to_string());
    }
    Ok(CreateAgentRequest {
        id: string_field(input, "id"),
        name,
        role: string_field(input, "role"),
        purpose: string_field(input, "purpose"),
        color: string_field(input, "color"),
        shape: string_field(input, "shape"),
        character_seed: string_field(input, "character_seed"),
        model: string_field(input, "model"),
        soul: string_field(input, "soul"),
        personality: string_field(input, "personality"),
        skills: string_list_field(input, "skills"),
        projects: string_list_field(input, "projects"),
    })
}

fn string_field(input: &Value, key: &str) -> Option<String> {
    input
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn string_list_field(input: &Value, key: &str) -> Option<Vec<String>> {
    let arr = input.get(key)?.as_array()?;
    Some(
        arr.iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .collect(),
    )
}

fn refuse_non_main(tool: &str) -> ScopedToolOutcome {
    err_out(
        "main_agent_required",
        &format!("Only the main agent can call {tool}"),
    )
}

fn err_out(code: &str, message: &str) -> ScopedToolOutcome {
    ScopedToolOutcome {
        is_error: true,
        output: json!({
            "ok": false,
            "outcome": "not_saved",
            "error": code,
            "reason": message,
            "message": message
        }),
    }
}
