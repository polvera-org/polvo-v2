use sandcrab_agent::llm::Usage;
use serde_json::Value;
use tokio::sync::mpsc;
use uuid::Uuid;

use super::{RuntimeEvent, TurnRequest};
use crate::types::{LimitWindow, UsageRecord};

/// Reports what an agent does as events of its run. Every harness uses it.
pub struct TurnOutput<'a> {
    req: &'a TurnRequest,
    provider: &'a str,
    account_alias: &'a str,
    sink: &'a mpsc::Sender<RuntimeEvent>,
    message: Option<Message>,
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

    /// A second call with the same id replaces the input.
    pub async fn tool_started(&mut self, id: &str, name: &str, input: &Value) {
        self.finish_message().await;
        self.send(RuntimeEvent::ToolStarted {
            tool_call_id: id.to_string(),
            name: name.to_string(),
            input: cut_texts(input),
        })
        .await;
    }

    /// `images` are the pictures that the agent got back, in base64.
    pub async fn tool_finished(
        &self,
        id: &str,
        is_error: bool,
        output: &Value,
        images: Vec<String>,
    ) {
        self.send(RuntimeEvent::ToolFinished {
            tool_call_id: id.to_string(),
            is_error,
            output: readable(output),
            images,
        })
        .await;
    }

    /// Records the usage of one response and the new totals of the run.
    pub async fn usage(&mut self, served_model: &str, usage: &Usage) {
        self.input_tokens += usage.prompt_tokens();
        self.output_tokens += usage.output_tokens;
        let cost_provenance = if usage.cost_nanousd.is_some() {
            "reported"
        } else {
            "unknown"
        };
        self.send(RuntimeEvent::UsageRecorded(Box::new(UsageRecord {
            // The attempts of a run share its id, and each response counts.
            dedupe_key: format!("{}:resp:{}", self.req.run_id, Uuid::new_v4().simple()),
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

    pub async fn limits(&self, windows: Vec<LimitWindow>) {
        self.send(RuntimeEvent::LimitsRead {
            provider: self.provider.to_string(),
            account_alias: self.account_alias.to_string(),
            windows,
        })
        .await;
    }

    pub fn has_usage(&self) -> bool {
        self.input_tokens + self.output_tokens > 0
    }
}

/// The most that is kept of a long text of a tool call, in characters, without the mark.
const TEXT_LIMIT: usize = 4_000;
/// How much of that is the end of the text: a long output says at its end why it failed.
const TEXT_END: usize = 2_500;

/// The same input with its long texts cut.
fn cut_texts(value: &Value) -> Value {
    match value {
        Value::String(text) => Value::String(cut(text)),
        Value::Array(items) => items.iter().map(cut_texts).collect(),
        Value::Object(fields) => fields
            .iter()
            .map(|(key, value)| (key.clone(), cut_texts(value)))
            .collect(),
        other => other.clone(),
    }
}

/// What a tool answered, as text that a person can read: never JSON.
fn readable(output: &Value) -> String {
    if let Some(text) = output.as_str().or(output["error"]["message"].as_str()) {
        return cut(text.trim());
    }
    if output["stdout"].is_string() || output["stderr"].is_string() {
        let streams = [&output["stdout"], &output["stderr"]];
        // Each is cut on its own, so a long one does not hide the end of the other.
        let texts = streams.map(|text| cut(text.as_str().unwrap_or_default().trim_end()));
        return texts.join("\n").trim_matches('\n').to_string();
    }
    for key in ["diff", "content", "output"] {
        if let Some(text) = output[key].as_str() {
            return cut(text.trim_end());
        }
    }
    // Files of a folder, files that match, and lines that match.
    let lists = ["entries", "paths", "matches"];
    if let Some(items) = lists.iter().find_map(|key| output[key].as_array()) {
        return cut(&items.iter().map(list_line).collect::<Vec<_>>().join("\n"));
    }
    cut(serde_yaml::to_string(output).unwrap_or_default().trim_end())
}

fn list_line(item: &Value) -> String {
    let path = item.as_str().or(item["path"].as_str()).unwrap_or_default();
    match (item["line_number"].as_u64(), item["line"].as_str()) {
        (Some(number), Some(line)) => format!("{path}:{number}: {line}"),
        _ if item["kind"] == "dir" => format!("{path}/"),
        _ => path.to_string(),
    }
}

/// A text over the limit keeps its start and its end, around a mark that says how much was left
/// out. The mark starts and ends with `…`, so no part of a name beside it reads as a whole name.
fn cut(text: &str) -> String {
    let Some(left_out @ 1..) = text.chars().count().checked_sub(TEXT_LIMIT) else {
        return text.to_string();
    };
    let mut places = text.char_indices().map(|(at, _)| at);
    let start_ends = places.nth(TEXT_LIMIT - TEXT_END).unwrap_or(text.len());
    // `nth` counts from the place after the one it gave last.
    let end_starts = places.nth(left_out - 1).unwrap_or(text.len());
    format!(
        "{}…\n[characters left out: {left_out}]\n…{}",
        &text[..start_ends],
        &text[end_starts..]
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_tool_answer_reads_as_text_and_never_as_json() {
        for (output, text) in [
            (
                json!({ "exit_code": 0, "stdout": "a\n", "stderr": "" }),
                "a",
            ),
            (
                json!({ "exit_code": 1, "stdout": "", "stderr": "no\n" }),
                "no",
            ),
            (json!({ "exit_code": 0, "stdout": "", "stderr": "" }), ""),
            (
                json!({ "error": { "code": "not_found", "message": "x: not found" } }),
                "x: not found",
            ),
            (json!({ "diff": "-a\n+b\n", "replacements": 1 }), "-a\n+b"),
            (
                json!({ "entries": [{ "kind": "dir", "mode": 509, "path": "wiki" }, { "kind": "file", "path": "a.md" }] }),
                "wiki/\na.md",
            ),
            (
                json!({ "paths": ["a.md", "b.md"], "truncated": false }),
                "a.md\nb.md",
            ),
            (
                json!({ "matches": [{ "path": "a.md", "line_number": 3, "line": "hi" }] }),
                "a.md:3: hi",
            ),
            (
                json!({ "process_id": "p1", "pid": 7 }),
                "pid: 7\nprocess_id: p1",
            ),
        ] {
            assert_eq!(readable(&output), text, "{output}");
        }
    }

    /// What `cut` keeps of a text that is `left_out` characters over the limit.
    fn kept(start: &str, left_out: usize, end: &str) -> String {
        format!("{start}…\n[characters left out: {left_out}]\n…{end}")
    }

    #[test]
    fn a_text_over_the_limit_keeps_its_start_and_its_end() {
        for length in [TEXT_LIMIT - 1, TEXT_LIMIT] {
            let text = "a".repeat(length);
            assert_eq!(cut(&text), text);
        }
        // Characters of two, three and four bytes on each side of both cuts.
        for over in [1, 2, 10_000] {
            let start: String = "é€🦀".chars().cycle().take(TEXT_LIMIT - TEXT_END).collect();
            let end: String = "🦀é€".chars().cycle().take(TEXT_END).collect();
            let middle: String = "€🦀é".chars().cycle().take(over).collect();
            assert_eq!(
                cut(&format!("{start}{middle}{end}")),
                kept(&start, over, &end)
            );
        }
    }

    #[test]
    fn the_error_in_the_last_line_of_a_long_output_is_kept() {
        let error = "error[E0308]: mismatched types";
        let long = format!("{}{error}", "Compiling é\n".repeat(1_000));
        let lines: Vec<&str> = long.lines().collect();
        for output in [
            json!(long),
            json!({ "error": { "message": long } }),
            json!({ "exit_code": 1, "stdout": long, "stderr": "" }),
            json!({ "exit_code": 1, "stdout": "a\n".repeat(5_000), "stderr": long }),
            json!({ "diff": long }),
            json!({ "content": long }),
            json!({ "output": long }),
            json!({ "matches": lines }),
            json!({ "log": lines }),
        ] {
            let text = readable(&output);
            // YAML quotes a line that has `: `.
            assert!(
                text.trim_end_matches('\'').ends_with(error),
                "{output}: {text}"
            );
            // One mark for each text that was cut: a command has two.
            let cuts = text.matches("\n[characters left out: ").count();
            assert!(cuts > 0, "{output}");
            assert!(text.chars().count() < cuts * (TEXT_LIMIT + 50), "{output}");
        }
    }

    #[test]
    fn each_stream_of_a_command_is_cut_on_its_own() {
        let failed = "test result: FAILED. 1 passed; 1 failed";
        // As `cargo test` answers: compile lines on stderr, failures on stdout.
        for (out, err) in [(3_500, 3_000), (6_000, 2_600)] {
            let stdout = format!("{}\n{failed}", "o".repeat(out));
            let stderr = format!("{}\nerror: test failed", "e".repeat(err));
            let text = readable(&json!({ "exit_code": 101, "stdout": stdout, "stderr": stderr }));
            assert_eq!(text, format!("{}\n{}", cut(&stdout), cut(&stderr)));
            assert!(text.contains(failed), "{out} and {err}: {text}");
            assert!(text.ends_with("error: test failed"), "{out} and {err}");
        }
    }

    #[test]
    fn a_command_with_one_stream_reads_as_that_stream() {
        let long = format!("{}the end", "a".repeat(TEXT_LIMIT));
        for output in [
            json!({ "stdout": long, "stderr": "" }),
            json!({ "stdout": "", "stderr": long }),
            json!({ "stdout": long }),
            json!({ "stderr": long }),
        ] {
            assert_eq!(readable(&output), cut(&long), "{output}");
        }
    }

    #[test]
    fn long_texts_of_an_input_are_cut() {
        let long = format!("{}the end", "é".repeat(TEXT_LIMIT));
        let input = cut_texts(&json!({ "edits": [{ "text": long }], "count": 2 }));
        let text = input["edits"][0]["text"].as_str().unwrap();
        assert!(text.contains("[characters left out: 7]"), "{text}");
        assert!(text.ends_with("éthe end"), "{text}");
        assert_eq!(input["count"], 2);
    }
}
