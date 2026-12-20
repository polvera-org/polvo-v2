use serde_json::{Value, json};

use super::tools::{ScopedToolOutcome, Tool, ToolCall, err_out, ok_out, string_field};
use crate::spaces::create_agent::create_specialist_agent;
use crate::types::{AgentId, CreateAgentRequest};

pub(super) fn create_agent() -> Tool {
    Tool {
        name: "create_agent",
        description: "Create a specialist with a stable id, or return the existing agent unchanged. Main agent only. Does not overwrite SOUL/yaml or edit Polvo core settings.",
        main_agent_only: true,
        input_schema: json!({
            "type": "object",
            "properties": {
                "id": { "type": "string", "description": "Stable agent id; derived from name when omitted" },
                "name": { "type": "string" },
                "purpose": { "type": "string" },
                "role": { "type": "string" },
                "personality": { "type": "string" },
                "soul": { "type": "string" },
                "character_seed": { "type": "string" },
                "shape": { "type": "string" },
                "color": { "type": "string" },
                "model": { "type": "string" },
                "skills": { "type": "array", "items": { "type": "string" } },
                "projects": { "type": "array", "items": { "type": "string" } }
            },
            "required": ["name"]
        }),
        run: run_create_agent,
    }
}

fn run_create_agent(call: &ToolCall<'_>) -> ScopedToolOutcome {
    let Some(name) = string_field(call.input, "name") else {
        return err_out(
            "invalid_create_agent",
            "name is required to create an agent",
        );
    };
    let field = |key| string_field(call.input, key);
    let req = CreateAgentRequest {
        id: field("id").map(AgentId::from),
        name,
        role: field("role"),
        purpose: field("purpose"),
        color: field("color"),
        shape: field("shape"),
        character_seed: field("character_seed"),
        model: field("model"),
        soul: field("soul"),
        personality: field("personality"),
        skills: string_list_field(call.input, "skills"),
        projects: string_list_field(call.input, "projects"),
    };
    match create_specialist_agent(
        call.space_root,
        call.space_id,
        call.agent_id,
        &req,
        call.extras.storage,
    ) {
        Ok(outcome) => ok_out(json!({
            "ok": true,
            "outcome": if outcome.created { "created" } else { "existing" },
            "created": outcome.created,
            "delegated_from": outcome.delegated_from,
            "checkpoint": outcome.checkpoint,
            "agent": outcome.agent
        })),
        Err(e) => err_out("create_agent_failed", &e.to_string()),
    }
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
