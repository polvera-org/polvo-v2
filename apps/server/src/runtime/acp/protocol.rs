use anyhow::{Result, bail};
use serde_json::{Value, json};

pub const MAX_FRAME_BYTES: usize = 1_048_576;

#[derive(Debug, Clone)]
pub struct RpcMessage {
    pub id: Option<Value>,
    pub method: Option<String>,
    pub params: Value,
    pub result: Option<Value>,
    pub error: Option<Value>,
}

pub fn encode_request(id: u64, method: &str, params: Value) -> Result<Vec<u8>> {
    let mut line = serde_json::to_vec(&json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": params,
    }))?;
    line.push(b'\n');
    if line.len() > MAX_FRAME_BYTES {
        bail!("ACP request exceeded {MAX_FRAME_BYTES} bytes");
    }
    Ok(line)
}

#[allow(dead_code)]
pub fn encode_notification(method: &str, params: Value) -> Result<Vec<u8>> {
    let mut line = serde_json::to_vec(&json!({
        "jsonrpc": "2.0",
        "method": method,
        "params": params,
    }))?;
    line.push(b'\n');
    Ok(line)
}

pub fn parse_frame(line: &str) -> Result<RpcMessage> {
    if line.len() > MAX_FRAME_BYTES {
        bail!("ACP frame exceeded {MAX_FRAME_BYTES} bytes");
    }
    let value: Value = serde_json::from_str(line)?;
    Ok(RpcMessage {
        id: value.get("id").cloned(),
        method: value
            .get("method")
            .and_then(|v| v.as_str())
            .map(ToOwned::to_owned),
        params: value.get("params").cloned().unwrap_or(Value::Null),
        result: value.get("result").cloned(),
        error: value.get("error").cloned(),
    })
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

pub fn session_new_params(cwd: &str, system_prompt: &str, mcp_servers: &Value) -> Value {
    json!({
        "cwd": cwd,
        "mcpServers": mcp_servers,
        "systemPrompt": {
            "mode": "append",
            "content": [{ "type": "text", "text": system_prompt }]
        }
    })
}

pub fn session_prompt_params(session_id: &str, text: &str) -> Value {
    json!({
        "sessionId": session_id,
        "prompt": [{ "type": "text", "text": text }]
    })
}

pub fn session_load_params(
    session_id: &str,
    cwd: &str,
    system_prompt: &str,
    mcp_servers: &Value,
) -> Value {
    json!({
        "sessionId": session_id,
        "cwd": cwd,
        "mcpServers": mcp_servers,
        "systemPrompt": {
            "mode": "append",
            "content": [{ "type": "text", "text": system_prompt }]
        }
    })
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

pub fn text_from_update(params: &Value) -> Option<String> {
    let update = params.get("update").unwrap_or(params);
    let kind = update
        .get("sessionUpdate")
        .or_else(|| update.get("session_update"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if kind != "agent_message_chunk" && kind != "agentMessageChunk" {
        return None;
    }
    update
        .get("content")
        .and_then(|c| c.get("text"))
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned)
}
