use sandcrab_agent::llm::Usage;
use serde_json::Value;
use tokio::sync::mpsc;
use uuid::Uuid;

use super::{RuntimeEvent, TurnRequest};
use crate::types::UsageRecord;

/// Reports what an agent does as events of its run. Every harness uses it.
pub struct TurnOutput<'a> {
    req: &'a TurnRequest,
    provider: &'a str,
    account_alias: &'a str,
    sink: &'a mpsc::Sender<RuntimeEvent>,
    message: Option<Message>,
    responses: u64,
    input_tokens: u64,
    output_tokens: u64,
}

struct Message {
    id: String,
    text: String,
}

impl<'a> TurnOutput<'a> {
    pub fn new(
        req: &'a TurnRequest,
        provider: &'a str,
        account_alias: &'a str,
        sink: &'a mpsc::Sender<RuntimeEvent>,
    ) -> Self {
        Self {
            req,
            provider,
            account_alias,
            sink,
            message: None,
            responses: 0,
            input_tokens: 0,
            output_tokens: 0,
        }
    }

    pub async fn send(&self, event: RuntimeEvent) {
        let _ = self.sink.send(event).await;
    }

    /// Adds text to the open message, or starts one.
    pub async fn text(&mut self, text: String) {
        let message_id = match &mut self.message {
            Some(message) => {
                message.text.push_str(&text);
                message.id.clone()
            }
            None => {
                let id = format!("msg_{}", Uuid::new_v4().simple());
                self.send(RuntimeEvent::MessageCreated {
                    message_id: id.clone(),
                    role: "assistant".to_string(),
                    text: String::new(),
                })
                .await;
                self.message = Some(Message {
                    id: id.clone(),
                    text: text.clone(),
                });
                id
            }
        };
        self.send(RuntimeEvent::MessageDelta { message_id, text })
            .await;
    }

    /// Ends the open message. Text after this starts a new one.
    pub async fn finish_message(&mut self) {
        if let Some(Message { id, text }) = self.message.take() {
            self.send(RuntimeEvent::MessageCompleted {
                message_id: id,
                text,
            })
            .await;
        }
    }

    /// A second call with the same id replaces the summary.
    pub async fn tool_started(&mut self, id: &str, name: &str, summary: String) {
        self.finish_message().await;
        self.send(RuntimeEvent::ToolStarted {
            tool_call_id: id.to_string(),
            name: name.to_string(),
            summary,
        })
        .await;
    }

    pub async fn tool_finished(&self, id: &str, is_error: bool, output: &Value) {
        self.send(RuntimeEvent::ToolFinished {
            tool_call_id: id.to_string(),
            is_error,
            summary: summarize_tool_output(output),
        })
        .await;
    }

    /// Records the usage of one response and the new totals of the run.
    pub async fn usage(&mut self, served_model: &str, usage: &Usage) {
        self.responses += 1;
        self.input_tokens += usage.prompt_tokens();
        self.output_tokens += usage.output_tokens;
        let cost_provenance = if usage.cost_nanousd.is_some() {
            "reported"
        } else {
            "unknown"
        };
        self.send(RuntimeEvent::UsageRecorded(Box::new(UsageRecord {
            dedupe_key: format!("{}:resp:{}", self.req.run_id, self.responses),
            space_id: self.req.space_id.clone(),
            agent_id: self.req.agent_id.clone(),
            thread_id: self.req.thread_id.clone(),
            run_id: self.req.run_id.clone(),
            provider: self.provider.to_string(),
            account_alias: self.account_alias.to_string(),
            served_model: served_model.to_string(),
            input_tokens: usage.prompt_tokens(),
            output_tokens: usage.output_tokens,
            cache_read_tokens: usage.cache_read_input_tokens,
            cache_write_tokens: usage.cache_creation_input_tokens,
            cost_nanousd: usage.cost_nanousd.map(|c| c as i64),
            cost_provenance: cost_provenance.to_string(),
            created_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        })))
        .await;
        self.send(RuntimeEvent::RunUsage {
            input_tokens: self.input_tokens,
            output_tokens: self.output_tokens,
        })
        .await;
    }

    pub fn has_usage(&self) -> bool {
        self.responses > 0
    }
}

pub fn summarize_tool_input(name: &str, input: &Value) -> String {
    if let Some(cmd) = input.get("command").and_then(Value::as_str) {
        return truncate_str(cmd, 160);
    }
    let path = input.get("path").or_else(|| input.get("file_path"));
    if let Some(path) = path.and_then(Value::as_str) {
        return format!("{name} {}", truncate_str(path, 140));
    }
    truncate_str(&input.to_string(), 160)
}

fn summarize_tool_output(output: &Value) -> String {
    if let Some(err) = output
        .get("error")
        .and_then(|v| v.get("message"))
        .and_then(Value::as_str)
    {
        return truncate_str(err, 200);
    }
    if let Some(text) = output.get("output").and_then(Value::as_str)
        && !text.trim().is_empty()
    {
        return truncate_str(text.trim(), 200);
    }
    if let Some(stdout) = output.get("stdout").and_then(Value::as_str)
        && !stdout.trim().is_empty()
    {
        return truncate_str(stdout.trim(), 200);
    }
    if let Some(stderr) = output.get("stderr").and_then(Value::as_str)
        && !stderr.trim().is_empty()
    {
        return truncate_str(stderr.trim(), 200);
    }
    truncate_str(&output.to_string(), 200)
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let out: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{out}...")
    } else {
        out
    }
}
