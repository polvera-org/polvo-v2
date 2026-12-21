//! qmd's MCP server, spoken to over the stdin and stdout of its sandbox.

use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;

use crate::sandbox::Program;
use crate::types::WikiSearchHit;

/// A search that takes longer than this means qmd is stuck.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);

pub(super) struct Conn {
    input: UnboundedSender<String>,
    lines: Receiver<String>,
    next_id: u64,
}

pub(super) struct CallError {
    pub(super) message: String,
    /// qmd is gone or stuck, rather than refusing this call.
    pub(super) stopped: bool,
}

impl CallError {
    fn stopped(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            stopped: true,
        }
    }
}

impl Conn {
    /// Must be called inside a tokio runtime.
    pub(super) fn new(mut program: Program) -> Self {
        let input = program.input.take().expect("a new program takes input");
        let (tx, lines) = channel();
        // Owns the program, and ends with it.
        tokio::spawn(async move {
            let mut rest = Vec::new();
            while let Some(chunk) = program.output.recv().await {
                rest.extend(chunk);
                while let Some(end) = rest.iter().position(|byte| *byte == b'\n') {
                    let line: Vec<u8> = rest.drain(..=end).collect();
                    if tx
                        .send(String::from_utf8_lossy(&line).into_owned())
                        .is_err()
                    {
                        return;
                    }
                }
            }
            let error = program.end().await.error;
            tracing::warn!(%error, "qmd stopped");
        });
        Self {
            input,
            lines,
            next_id: 0,
        }
    }

    pub(super) fn query(
        &mut self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<WikiSearchHit>, CallError> {
        let query = plain_words(query);
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let arguments = json!({
            "searches": [{ "type": "lex", "query": query }, { "type": "vec", "query": query }],
            "collections": ["wiki"],
            "limit": limit,
            "rerank": false,
        });
        let result = self.call("query", arguments, ANSWER_TIMEOUT)?;
        let hits = result["structuredContent"]["results"]
            .as_array()
            .map(|items| items.iter().filter_map(hit).collect())
            .unwrap_or_default();
        Ok(hits)
    }

    /// Call a tool of qmd's MCP server and wait for its answer.
    pub(super) fn call(
        &mut self,
        tool: &str,
        arguments: Value,
        timeout: Duration,
    ) -> Result<Value, CallError> {
        self.next_id += 1;
        let id = self.next_id;
        let request = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": tool, "arguments": arguments },
        });
        self.input
            .send(format!("{request}\n"))
            .map_err(|err| CallError::stopped(format!("qmd stopped: {err}")))?;
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = self
                .lines
                .recv_timeout(left)
                .map_err(|_| CallError::stopped("qmd did not answer"))?;
            let Ok(message) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if message["id"] != id {
                continue;
            }
            let result = &message["result"];
            if message.get("error").is_some() || result["isError"] == true {
                let text = result["content"][0]["text"].as_str().map(str::to_string);
                return Err(CallError {
                    message: text.unwrap_or_else(|| message["error"].to_string()),
                    stopped: false,
                });
            }
            return Ok(result.clone());
        }
    }
}

/// The words of a query, without what qmd reads as syntax: quotes, and `-` that excludes a word.
fn plain_words(query: &str) -> String {
    query
        .replace('"', " ")
        .split_whitespace()
        .map(|word| word.trim_start_matches('-'))
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn hit(item: &Value) -> Option<WikiSearchHit> {
    let path = item["file"].as_str()?;
    if !path.starts_with("wiki/") || path.split('/').any(|part| part == "..") {
        return None;
    }
    Some(WikiSearchHit {
        path: path.to_string(),
        title: item["title"].as_str().unwrap_or(path).to_string(),
        heading: None,
        score: item["score"].as_f64().unwrap_or(0.0),
        snippet: snippet(item["snippet"].as_str().unwrap_or("")),
    })
}

/// qmd's snippet without its line numbers and its `@@ … @@` header, on one line.
fn snippet(text: &str) -> String {
    let text = text
        .lines()
        .map(|line| {
            let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            match line[digits..].strip_prefix(':') {
                Some(rest) if digits > 0 => rest.trim(),
                _ => line.trim(),
            }
        })
        .filter(|line| !line.is_empty() && !line.starts_with("@@"))
        .collect::<Vec<_>>()
        .join(" ");
    if text.chars().count() > 220 {
        format!("{}...", text.chars().take(217).collect::<String>())
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_words_drop_quotes_and_exclusions() {
        assert_eq!(
            plain_words(r#""paid leave" -holiday"#),
            "paid leave holiday"
        );
        assert_eq!(plain_words(" - \" "), "");
    }

    #[test]
    fn snippet_drops_line_numbers_and_header() {
        let text = "7: @@ -6,4 @@ (5 before, 0 after)\n8: \n9: The script redeploys.\n10: Post in #incidents\n11: ";
        assert_eq!(snippet(text), "The script redeploys. Post in #incidents");
    }

    #[test]
    fn hits_stay_in_the_wiki() {
        assert!(hit(&json!({ "file": "wiki/a.md" })).is_some());
        assert!(hit(&json!({ "file": "wiki/../secret.md" })).is_none());
        assert!(hit(&json!({ "file": "other/a.md" })).is_none());
    }
}
