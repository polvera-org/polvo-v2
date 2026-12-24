//! One call of an extension's `receive` program, in a no-network, no-credentials sandbox.
//!
//! Untrusted webhook input crosses into Polvo here, so every piece of output is bounded:
//! - Stdout is capped at [`MAX_OUTPUT_BYTES`] (64 KiB) before JSON parsing; `text` and `data`
//!   together fit inside that cap.
//! - Only `null` (drop) or an object with the exact keys `event`, `id`, `conversation`, `from`,
//!   `text`, optional `data` and optional `restricted` is accepted. Unknown keys are refused.
//! - `event` must be a valid [`EventName`] belonging to this extension and declared in its
//!   manifest.
//! - `id`, `conversation` and `from` are trimmed, non-empty, free of control characters, and at
//!   most [`MAX_KEY_CHARS`] (256) characters each.
//! - Stderr on failure is trimmed and cut to its last [`MAX_ERROR_CHARS`] (400) characters.
//!   No credentials are passed in, so masking does not apply.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use sandcrab_sdk::MountMode;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Semaphore;

use super::load;
use crate::sandbox::{JobSandbox, SandboxEnvironment};
use crate::types::{EventName, ExtensionId};

/// How long `receive` may run: it only parses a webhook into JSON with no network.
const TIME_LIMIT: Duration = Duration::from_secs(15);
/// Maximum stdout bytes kept from `receive` (64 KiB). Bounds `text` and `data` together.
const MAX_OUTPUT_BYTES: usize = 64 * 1024;
/// Maximum characters kept for `id`, `conversation`, and `from`.
const MAX_KEY_CHARS: usize = 256;
/// Where `receive` finds its extension's folder. It starts there.
const GUEST_DIR: &str = "/extension";
/// How much of stderr is kept when `receive` fails: its end.
const MAX_ERROR_CHARS: usize = 400;
/// How many `receive` sandboxes run at once in the whole server, apart from action slots so a
/// webhook burst cannot starve outgoing actions or exhaust a small host.
const MAX_RUNNING_RECEIVES: usize = 2;
static RUNNING_RECEIVES: Semaphore = Semaphore::const_new(MAX_RUNNING_RECEIVES);

/// What `receive` reads on stdin, as one JSON object. It gets no credentials and no settings.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct ReceiveInput {
    /// Request headers (lowercase header names).
    pub headers: BTreeMap<String, String>,
    /// The verified raw request body as UTF-8 text.
    pub body: String,
}

/// An event produced by `receive`, after Polvo checks its shape, declaration and bounds.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReceivedEvent {
    /// Full event name (e.g. `slack.mention`), belonging to this extension and declared in its
    /// manifest.
    pub event: EventName,
    /// Service event id for deduplication (non-empty, at most 256 characters, no control chars).
    pub id: String,
    /// Conversation key mapping to one chat (non-empty, at most 256 characters, no control chars).
    pub conversation: String,
    /// Sender id for the allowlist (non-empty, at most 256 characters, no control chars).
    pub from: String,
    /// Event message text for the agent (may be empty; bounded by the 64 KiB stdout cap).
    pub text: String,
    /// Service-specific data passed to workflow actions (bounded by the 64 KiB stdout cap).
    pub data: Value,
    /// When true, only allowlisted senders may start work even when the extension is open to
    /// everyone.
    pub restricted: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawReceivedEvent {
    event: String,
    id: String,
    conversation: String,
    from: String,
    text: String,
    #[serde(default)]
    data: Value,
    #[serde(default)]
    restricted: bool,
}

/// Runs an extension's `receive` program once in a fresh sandbox with the network off, no
/// credentials, no space mounts, and only the extension's folder mounted read-only at
/// `/extension`.
///
/// At most [`MAX_RUNNING_RECEIVES`] run at once: callers wait for a slot before the sandbox
/// starts, and the wait and sandbox start are not counted toward [`TIME_LIMIT`].
///
/// Returns `Ok(None)` when `receive` answers `null` (drop the webhook), `Ok(Some(event))` when it
/// answers with a valid declared event, or `Err` on failure, timeout, oversized output, or invalid
/// output.
pub async fn run_receive(
    data_dir: &Path,
    id: &ExtensionId,
    input: &ReceiveInput,
) -> Result<Option<ReceivedEvent>> {
    let extension = load(data_dir, id)?;
    let Some(program) = extension.manifest.receive.as_ref() else {
        bail!("extension {id} has no `receive` program");
    };
    let argv: Vec<&str> = program.run.iter().map(String::as_str).collect();
    let stdin_json = serde_json::to_string(input)?;

    // Network is always off for `receive`, regardless of any space setting.
    let mut env = SandboxEnvironment::new(false);
    env.default_cwd = GUEST_DIR.to_string();
    env.mount(&extension.dir, GUEST_DIR, MountMode::ReadOnly);

    let _slot = RUNNING_RECEIVES
        .acquire()
        .await
        .expect("the semaphore is never closed");
    let sandbox = JobSandbox::start(data_dir, env).await?;
    let printed = tokio::time::timeout(TIME_LIMIT, printed_by(&sandbox, &argv, stdin_json)).await;
    sandbox.stop().await;

    let printed = match printed {
        Ok(Ok(printed)) => printed,
        Ok(Err(err)) => bail!(
            "extension {id} receive failed: {}",
            trim_error(&format!("{err:#}"))
        ),
        Err(_) => bail!(
            "extension {id} receive ran longer than {} seconds and was stopped",
            TIME_LIMIT.as_secs()
        ),
    };
    parse_output(id, &extension.manifest.events, &printed)
}

/// Gives `receive` its input and collects up to [`MAX_OUTPUT_BYTES`] of stdout. Dropping this
/// stops the program.
async fn printed_by(sandbox: &JobSandbox, argv: &[&str], input: String) -> Result<String> {
    let mut program = sandbox.spawn(argv)?;
    if let Some(stdin) = program.input.take() {
        // A program that has ended reads nothing, and its end says why.
        let _ = stdin.send(input);
    }
    let mut printed = Vec::new();
    while let Some(chunk) = program.output.recv().await {
        printed.extend(chunk);
        if printed.len() > MAX_OUTPUT_BYTES {
            bail!("it printed more than 64 KiB and was stopped");
        }
    }
    let end = program.end().await;
    if !end.success {
        if end.error.trim().is_empty() {
            bail!("it ended with an error and said nothing");
        }
        bail!("{}", end.error);
    }
    String::from_utf8(printed).context("it printed text that is not UTF-8")
}

fn parse_output(
    id: &ExtensionId,
    declared_events: &BTreeMap<String, super::EventSpec>,
    printed: &str,
) -> Result<Option<ReceivedEvent>> {
    let parsed: Option<RawReceivedEvent> = serde_json::from_str(printed)
        .with_context(|| format!("extension {id} receive did not answer with an event or null"))?;
    let Some(raw) = parsed else {
        return Ok(None);
    };
    let event: EventName = raw
        .event
        .parse()
        .map_err(|err| anyhow!("extension {id} receive returned invalid event: {err}"))?;
    if event.extension != *id || !declared_events.contains_key(event.event()) {
        bail!("extension {id} receive returned undeclared event {event}");
    }
    let event_id = bounded_key(id, "id", &raw.id)?;
    let conversation = bounded_key(id, "conversation", &raw.conversation)?;
    let from = bounded_key(id, "from", &raw.from)?;
    Ok(Some(ReceivedEvent {
        event,
        id: event_id,
        conversation,
        from,
        text: raw.text,
        data: raw.data,
        restricted: raw.restricted,
    }))
}

fn bounded_key(id: &ExtensionId, field: &str, value: &str) -> Result<String> {
    let value = value.trim();
    if value.is_empty() {
        bail!("extension {id} receive returned an empty `{field}`");
    }
    if value.chars().count() > MAX_KEY_CHARS {
        bail!("extension {id} receive returned `{field}` longer than {MAX_KEY_CHARS} characters");
    }
    if value.chars().any(char::is_control) {
        bail!("extension {id} receive returned control characters in `{field}`");
    }
    Ok(value.to_string())
}

fn trim_error(error: &str) -> String {
    let trimmed = error.trim();
    let start = trimmed.char_indices().rev().nth(MAX_ERROR_CHARS - 1);
    trimmed[start.map_or(0, |(at, _)| at)..].to_string()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::extensions::EventSpec;

    fn declared() -> BTreeMap<String, EventSpec> {
        [(
            "mention".to_string(),
            EventSpec {
                description: "Mention".into(),
            },
        )]
        .into()
    }

    #[test]
    fn parse_output_accepts_null_and_declared_event() {
        let id: ExtensionId = "slack".parse().unwrap();
        assert_eq!(parse_output(&id, &declared(), "null\n").unwrap(), None);

        let full = json!({
            "event": "slack.mention",
            "id": " Ev1 ",
            "conversation": "C1:1700.1",
            "from": "U1",
            "text": "hello",
            "data": { "channel": "C1" },
            "restricted": true,
        })
        .to_string();
        assert_eq!(
            parse_output(&id, &declared(), &full).unwrap(),
            Some(ReceivedEvent {
                event: "slack.mention".parse().unwrap(),
                id: "Ev1".into(),
                conversation: "C1:1700.1".into(),
                from: "U1".into(),
                text: "hello".into(),
                data: json!({ "channel": "C1" }),
                restricted: true,
            })
        );

        // `data` and `restricted` default to null and false.
        let minimal = json!({
            "event": "slack.mention",
            "id": "Ev2",
            "conversation": "C1:1700.2",
            "from": "U2",
            "text": "",
        })
        .to_string();
        let parsed = parse_output(&id, &declared(), &minimal).unwrap().unwrap();
        assert_eq!(parsed.data, Value::Null);
        assert!(!parsed.restricted);
    }

    #[test]
    fn parse_output_refuses_bad_events_empty_or_overlong_keys_and_unknown_fields() {
        let id: ExtensionId = "slack".parse().unwrap();
        let bad_cases = [
            ("", "did not answer with an event or null"),
            ("not json", "did not answer with an event or null"),
            (
                r#"{"event":"slack.dm","id":"1","conversation":"c","from":"u","text":""}"#,
                "undeclared event slack.dm",
            ),
            (
                r#"{"event":"other.mention","id":"1","conversation":"c","from":"u","text":""}"#,
                "undeclared event other.mention",
            ),
            (
                r#"{"event":"mention","id":"1","conversation":"c","from":"u","text":""}"#,
                "invalid event",
            ),
            (
                r#"{"event":"slack.mention","id":" ","conversation":"c","from":"u","text":""}"#,
                "empty `id`",
            ),
            (
                r#"{"event":"slack.mention","id":"1","conversation":"","from":"u","text":""}"#,
                "empty `conversation`",
            ),
            (
                r#"{"event":"slack.mention","id":"1","conversation":"c","from":"","text":""}"#,
                "empty `from`",
            ),
            (
                r#"{"event":"slack.mention","id":"1","conversation":"c","from":"U1\nU2","text":""}"#,
                "control characters in `from`",
            ),
            (
                r#"{"event":"slack.mention","id":"1","conversation":"c","from":"u","text":"","extra":1}"#,
                "unknown field `extra`",
            ),
        ];
        for (raw, why) in bad_cases {
            let err = format!("{:#}", parse_output(&id, &declared(), raw).unwrap_err());
            assert!(err.contains(why), "{raw}\n--- error: {err}");
        }

        let too_long = json!({
            "event": "slack.mention",
            "id": "x".repeat(MAX_KEY_CHARS + 1),
            "conversation": "c",
            "from": "u",
            "text": "",
        })
        .to_string();
        let err = format!(
            "{:#}",
            parse_output(&id, &declared(), &too_long).unwrap_err()
        );
        assert!(err.contains("longer than 256"), "{err}");
    }

    #[test]
    fn trim_error_keeps_the_last_400_characters() {
        let long = format!("prefix-{}", "x".repeat(MAX_ERROR_CHARS));
        assert_eq!(trim_error(&long), "x".repeat(MAX_ERROR_CHARS));
    }
}
