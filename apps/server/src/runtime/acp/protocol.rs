use serde::Deserialize;
use serde_json::{Value, json};

/// A request, a notification or a response.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct RpcMessage {
    pub id: Option<Value>,
    pub method: Option<String>,
    pub params: Value,
    pub result: Value,
    pub error: Option<Value>,
}

pub fn request(id: u64, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

pub fn notification(method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "method": method, "params": params })
}

/// The answer to a request of the agent. The sandbox is the boundary, so every permission is given.
pub fn answer(id: &Value, method: &str, params: &Value) -> Value {
    if method != "session/request_permission" {
        return json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": format!("Method not found: {method}") }
        });
    }
    let option = |kind: &str| {
        let options = params["options"].as_array()?;
        options.iter().find(|option| option["kind"] == kind)
    };
    let outcome = match option("allow_once").or_else(|| option("allow_always")) {
        Some(option) => json!({ "outcome": "selected", "optionId": option["optionId"] }),
        None => json!({ "outcome": "cancelled" }),
    };
    json!({ "jsonrpc": "2.0", "id": id, "result": { "outcome": outcome } })
}

pub fn initialize_params() -> Value {
    json!({
        "protocolVersion": 1,
        "clientCapabilities": {
            "fs": { "readTextFile": false, "writeTextFile": false },
            "terminal": false
        },
        "clientInfo": { "name": "polvo", "version": "1" }
    })
}

/// For `session/new`, and with a `sessionId` for `session/load`. Claude Code reads `systemPrompt`,
/// Antigravity reads `_meta.antigravity`. Claude Code also passes on the stream events of the model,
/// which hold the usage of each reply, and repeats each message of the owner when the agent has it.
pub fn session_params(cwd: &str, system_prompt: &str, mcp_servers: &Value) -> Value {
    json!({
        "cwd": cwd,
        "mcpServers": mcp_servers,
        "systemPrompt": {
            "mode": "append",
            "content": [{ "type": "text", "text": system_prompt }]
        },
        "_meta": {
            "antigravity": { "systemPrompt": { "append": system_prompt } },
            "claudeCode": { "emitRawSDKMessages": [{ "type": "stream_event" }, { "type": "user", "origin": "human" }] }
        }
    })
}

/// The text is the last block, and nothing is added to it: Claude Code runs a command such as
/// `/compact` only then.
pub fn session_prompt_params(session_id: &str, context: &str, text: &str) -> Value {
    let blocks = [context, text]
        .into_iter()
        .skip(usize::from(context.is_empty()));
    let blocks: Vec<Value> = blocks
        .map(|text| json!({ "type": "text", "text": text }))
        .collect();
    json!({ "sessionId": session_id, "prompt": blocks })
}

/// A message for the turn that runs. With `promptRequired`, one that comes after the turn is refused:
/// it would start a turn that Polvo does not know.
pub fn session_steering_params(session_id: &str, text: &str) -> Value {
    let mut params = session_prompt_params(session_id, "", text);
    params["_meta"] = json!({ "steering": { "idleBehavior": "promptRequired" } });
    params
}

pub fn session_set_mode_params(session_id: &str, mode_id: &str) -> Value {
    json!({
        "sessionId": session_id,
        "modeId": mode_id
    })
}

pub fn session_set_model_params(session_id: &str, model: &str) -> Value {
    json!({
        "sessionId": session_id,
        "configId": "model",
        "value": model
    })
}

pub fn session_cancel_params(session_id: &str) -> Value {
    json!({ "sessionId": session_id })
}
