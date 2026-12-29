use std::collections::HashMap;

use chrono::Utc;
use sandcrab_agent::llm::Usage;
use serde_json::{Value, json};

use crate::runtime::limits::claude_windows;
use crate::runtime::turn_output::TurnOutput;

/// Turns the `session/update` messages of one turn into events.
#[derive(Default)]
pub struct Updates {
    message_id: Option<String>,
    has_text: bool,
    tools: HashMap<String, Tool>,
    /// The model and the usage of each reply, as Claude Code streams them.
    replies: Vec<(String, Usage)>,
}

#[derive(Default)]
struct Tool {
    name: String,
    input: Value,
    finished: bool,
}

impl Updates {
    pub async fn report(&mut self, update: &Value, output: &mut TurnOutput<'_>) {
        match update["sessionUpdate"].as_str() {
            Some("agent_message_chunk") => self.text(update, output).await,
            Some("tool_call" | "tool_call_update") => self.tool(update, output).await,
            Some("usage_update") => {
                let windows = claude_windows(update, Utc::now());
                if !windows.is_empty() {
                    output.limits(windows).await;
                }
            }
            _ => {}
        }
    }

    /// Whether the agent said something in this turn.
    pub fn has_text(&self) -> bool {
        self.has_text
    }

    /// Reads the usage in a stream event of the Anthropic API. A reply says it at its start, and
    /// its total so far later.
    pub fn count_reply(&mut self, event: &Value) {
        let message = &event["message"];
        if event["type"] == "message_start" {
            let model = message["model"].as_str().unwrap_or_default();
            self.replies.push((model.to_string(), Usage::default()));
        }
        if let Some((_, usage)) = self.replies.last_mut() {
            usage.merge_json(&message["usage"]);
            usage.merge_json(&event["usage"]);
        }
    }

    /// Records what each reply used, for a turn that ended without a result.
    pub async fn report_replies(&self, output: &mut TurnOutput<'_>) {
        for (model, usage) in &self.replies {
            output.usage(model, usage).await;
        }
    }

    async fn text(&mut self, update: &Value, output: &mut TurnOutput<'_>) {
        let Some(text) = update["content"]["text"].as_str() else {
            return;
        };
        let message_id = update["messageId"].as_str();
        if message_id != self.message_id.as_deref() {
            output.finish_message().await;
            self.message_id = message_id.map(ToOwned::to_owned);
        }
        self.has_text |= !text.trim().is_empty();
        if !text.is_empty() {
            output.text(text.to_string()).await;
        }
    }

    /// The input of a tool can arrive in parts, after the tool was announced.
    async fn tool(&mut self, update: &Value, output: &mut TurnOutput<'_>) {
        let Some(id) = update["toolCallId"].as_str() else {
            return;
        };
        let tool = self.tools.entry(id.to_string()).or_default();
        if tool.finished {
            return;
        }
        let is_new = tool.name.is_empty();
        if is_new {
            let name = update["name"].as_str().or(update["kind"].as_str());
            tool.name = name.unwrap_or("tool").to_string();
        }
        let input = &update["rawInput"];
        let input = if input.as_object().is_some_and(|input| !input.is_empty()) {
            input.clone()
        } else if is_new {
            json!({ "description": update["title"] })
        } else {
            tool.input.clone()
        };
        if is_new || input != tool.input {
            output.tool_started(id, &tool.name, &input).await;
            tool.input = input;
        }
        if let Some(status @ ("completed" | "failed")) = update["status"].as_str() {
            tool.finished = true;
            output
                .tool_finished(
                    id,
                    status == "failed",
                    &tool_output(update),
                    images_of(&update["content"]),
                )
                .await;
        }
    }
}

fn tool_output(update: &Value) -> Value {
    if let Some(diff) = diff_of(&update["content"]) {
        return json!({ "diff": diff });
    }
    let raw = &update["rawOutput"];
    if raw.is_object() {
        return raw.clone();
    }
    let text = text_of(raw).or_else(|| text_of(&update["content"]));
    json!({ "output": text.as_deref().unwrap_or("(no output)") })
}

/// The changes of an edit: the lines that went, then the lines that came.
fn diff_of(content: &Value) -> Option<String> {
    let mut lines = Vec::new();
    for block in content.as_array()?.iter().filter(|b| b["type"] == "diff") {
        for (sign, key) in [("-", "oldText"), ("+", "newText")] {
            let text = block[key].as_str().unwrap_or_default();
            lines.extend(text.lines().map(|line| format!("{sign}{line}")));
        }
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// The pictures among the blocks of a result, in base64.
fn images_of(content: &Value) -> Vec<String> {
    let blocks = content.as_array().into_iter().flatten();
    blocks
        .map(|block| &block["content"])
        .filter(|content| content["type"] == "image")
        .filter_map(|image| image["data"].as_str().map(ToOwned::to_owned))
        .collect()
}

/// The text of a string, or of a list of text blocks.
fn text_of(value: &Value) -> Option<String> {
    let text = match value {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter_map(|block| block["text"].as_str().or(block["content"]["text"].as_str()))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => return None,
    };
    (!text.trim().is_empty()).then_some(text)
}

/// Records what the prompt used: one record per model when the agent lists them.
pub async fn report_usage(result: &Value, model: &str, output: &mut TurnOutput<'_>) {
    if let Some(rows) = result["_meta"]["quota"]["model_usage"].as_array()
        && !rows.is_empty()
    {
        for row in rows {
            let usage = usage(&row["token_count"], "cachedInputTokens");
            output
                .usage(row["model"].as_str().unwrap_or(model), &usage)
                .await;
        }
    } else if result["usage"].is_object() {
        let usage = usage(&result["usage"], "cachedReadTokens");
        output.usage(model, &usage).await;
    }
}

fn usage(tokens: &Value, cache_read: &str) -> Usage {
    let count = |name: &str| tokens[name].as_u64().unwrap_or(0);
    Usage {
        input_tokens: count("inputTokens"),
        output_tokens: count("outputTokens"),
        cache_creation_input_tokens: count("cachedWriteTokens"),
        cache_read_input_tokens: count(cache_read),
        ..Usage::default()
    }
}
