//! One call of an extension's `receive` program, in a no-network, no-credentials sandbox.
//!
//! Untrusted webhook input crosses into Polvo here, so every piece of output is bounded:
//! - Stdout is capped at [`MAX_EVENT_BYTES`] (64 KiB) before JSON parsing; `text` and `data`
//!   together fit inside that cap.
//! - Only `null` (drop) or a JSON object with the exact keys `event`, `id`, `conversation`,
//!   `from`, `text`, optional `data` and optional `restricted` is accepted. Unknown keys are
//!   refused, and so is a list of the values in that order.
//! - `event` must be a valid [`EventName`] belonging to this extension and declared in its
//!   manifest.
//! - `id`, `conversation` and `from` are trimmed, non-empty, at most 256 characters
//!   each, and refused with a control or an invisible character: see [`bounded_key`].
//! - `text` loses its control characters other than a new line and a tab. It keeps invisible
//!   characters, because emoji and right-to-left writing need them. `data` is kept as it is.
//! - Every error has at most [`MAX_ERROR_CHARS`] (400) characters and no control or invisible
//!   character, whatever `receive` printed: [`bounded_error`] at the one way out of
//!   [`run_receive`]. No credentials are passed in, so masking does not apply.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use sandcrab_sdk::MountMode;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Semaphore;

use super::load;
use crate::sandbox::{JobSandbox, SandboxEnvironment};
use crate::types::{EventName, ExtensionId, bounded_key, one_line};

/// How long `receive` may run: it only parses a webhook into JSON with no network.
const TIME_LIMIT: Duration = Duration::from_secs(15);
/// How large an event may be as JSON (64 KiB), so also the most that `receive` may print. Bounds
/// `text` and `data` together.
pub const MAX_EVENT_BYTES: usize = 64 * 1024;
/// Where `receive` finds its extension's folder. It starts there.
const GUEST_DIR: &str = "/extension";
/// How long an error of [`run_receive`] may be.
const MAX_ERROR_CHARS: usize = 400;
/// How much of that is the start of a longer error, which says what failed. The rest is its end,
/// which holds the last thing the program said.
const ERROR_START_CHARS: usize = 120;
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

/// An event produced by `receive`, after Polvo checks its shape, declaration and bounds. A
/// workflow run that it starts keeps it as its input.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// Event message text for the agent (may be empty; bounded by the 64 KiB stdout cap). It has
    /// no control character other than a new line and a tab, so no NUL and no escape code. It is
    /// still a stranger's text and may hold invisible characters and any markup: escape it
    /// wherever it is shown.
    pub text: String,
    /// Service-specific data passed to workflow actions (bounded by the 64 KiB stdout cap).
    /// Nothing inside it is checked or cleaned.
    pub data: Value,
    /// When true, only allowlisted senders may start work even when the extension is open to
    /// everyone.
    pub restricted: bool,
}

impl ReceivedEvent {
    /// The event with its keys as [`bounded_key`] wants them, and its text without control
    /// characters. Every event goes through this before it is saved, also one of Polvo itself.
    pub fn bounded(self) -> Result<Self, String> {
        Ok(Self {
            id: bounded_key("id", &self.id)?,
            conversation: bounded_key("conversation", &self.conversation)?,
            from: bounded_key("from", &self.from)?,
            text: self
                .text
                .chars()
                .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
                .collect(),
            ..self
        })
    }
}

/// Why [`run_receive`] gives no answer: one sentence that is safe to keep and to show, see
/// [`bounded_error`].
#[derive(Debug)]
pub enum ReceiveError {
    /// The program never started: the sandbox could not start, or the extension's files cannot be
    /// read. That says nothing about the request, so it is worth another try.
    NotRun(String),
    /// The program failed, was stopped, or did not answer with an event. A sandbox that was lost
    /// while it ran is here too: the request may be what broke it, and would break it again.
    Failed(String),
}

impl fmt::Display for ReceiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Self::NotRun(why) | Self::Failed(why)) = self;
        f.write_str(why)
    }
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
/// answers with a valid declared event, or [`ReceiveError`].
pub async fn run_receive(
    data_dir: &Path,
    id: &ExtensionId,
    input: &ReceiveInput,
) -> Result<Option<ReceivedEvent>, ReceiveError> {
    let (printed, declared) = match output_of(data_dir, id, input).await {
        Ok(output) => output,
        Err(err) => {
            let error = format!("extension {id} receive could not run: {err:#}");
            return Err(ReceiveError::NotRun(bounded_error(&error)));
        }
    };
    printed
        .and_then(|printed| parse_output(id, &declared, &printed))
        .map_err(|err| ReceiveError::Failed(bounded_error(&format!("{err:#}"))))
}

/// What `receive` printed or how it failed, with the events of the manifest. An error means that
/// the program never started.
async fn output_of(
    data_dir: &Path,
    id: &ExtensionId,
    input: &ReceiveInput,
) -> Result<(Result<String>, BTreeMap<String, super::EventSpec>)> {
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
        Ok(printed) => printed?.map_err(|err| anyhow!("extension {id} receive failed: {err:#}")),
        Err(_) => Err(anyhow!(
            "extension {id} receive ran longer than {} seconds and was stopped",
            TIME_LIMIT.as_secs()
        )),
    };
    Ok((printed, extension.manifest.events))
}

/// Gives `receive` its input and collects up to [`MAX_EVENT_BYTES`] of stdout. Dropping this
/// stops the program. The outer error means that it never started.
async fn printed_by(sandbox: &JobSandbox, argv: &[&str], input: String) -> Result<Result<String>> {
    let mut program = sandbox.spawn(argv)?;
    if let Some(stdin) = program.input.take() {
        // A program that has ended reads nothing, and its end says why.
        let _ = stdin.send(input);
    }
    let mut printed = Vec::new();
    while let Some(chunk) = program.output.recv().await {
        printed.extend(chunk);
        if printed.len() > MAX_EVENT_BYTES {
            return Ok(Err(anyhow!("it printed more than 64 KiB and was stopped")));
        }
    }
    let end = program.end().await;
    if !end.started {
        bail!(end.error);
    }
    Ok(match end.success {
        true => String::from_utf8(printed).context("it printed text that is not UTF-8"),
        false if end.error.trim().is_empty() => {
            Err(anyhow!("it ended with an error and said nothing"))
        }
        false => Err(anyhow!(end.error)),
    })
}

fn parse_output(
    id: &ExtensionId,
    declared_events: &BTreeMap<String, super::EventSpec>,
    printed: &str,
) -> Result<Option<ReceivedEvent>> {
    let not_an_answer = || format!("extension {id} receive did not answer with an event or null");
    // serde would also read an event from a list of its values, so only `{` starts one.
    if !printed.trim_start().starts_with('{') {
        serde_json::from_str::<()>(printed).with_context(not_an_answer)?;
        return Ok(None);
    }
    let raw: RawReceivedEvent = serde_json::from_str(printed).with_context(not_an_answer)?;
    let event: EventName = raw
        .event
        .parse()
        .map_err(|err| anyhow!("extension {id} receive returned invalid event: {err}"))?;
    if event.extension != *id || !declared_events.contains_key(event.event()) {
        bail!("extension {id} receive returned undeclared event {event}");
    }
    let event = ReceivedEvent {
        event,
        id: raw.id,
        conversation: raw.conversation,
        from: raw.from,
        text: raw.text,
        data: raw.data,
        restricted: raw.restricted,
    };
    let event = event.bounded();
    event
        .map(Some)
        .map_err(|why| anyhow!("extension {id} receive returned {why}"))
}

/// An error as it leaves [`run_receive`]: [`one_line`], and a text longer than
/// [`MAX_ERROR_CHARS`] keeps its start and its end around ` … `.
fn bounded_error(error: &str) -> String {
    let chars: Vec<char> = one_line(error).chars().collect();
    if chars.len() <= MAX_ERROR_CHARS {
        return chars.into_iter().collect();
    }
    let end = chars.len() - (MAX_ERROR_CHARS - ERROR_START_CHARS - 3);
    chars[..ERROR_START_CHARS]
        .iter()
        .chain(&[' ', '…', ' '])
        .chain(&chars[end..])
        .collect()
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
                "control or invisible characters in `from`",
            ),
            (
                // A right-to-left override and a zero-width space: it would look like `U1`.
                r#"{"event":"slack.mention","id":"1","conversation":"c","from":"U1\u202e\u200b","text":""}"#,
                "control or invisible characters in `from`",
            ),
            (
                r#"{"event":"slack.mention","id":"1","conversation":"c\u200d","from":"u","text":""}"#,
                "control or invisible characters in `conversation`",
            ),
            (
                // The values in the order of the keys are not an event.
                r#"["slack.mention","1","c","u","hi"]"#,
                "did not answer with an event or null",
            ),
            ("[]", "did not answer with an event or null"),
            ("null null", "did not answer with an event or null"),
            (
                r#"{"event":"slack.mention","id":"1","id":"2","conversation":"c","from":"u","text":""}"#,
                "duplicate field `id`",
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
            "id": "x".repeat(257),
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
    fn text_loses_control_characters_but_keeps_lines_tabs_and_invisible_ones() {
        let id: ExtensionId = "slack".parse().unwrap();
        let raw = json!({
            "event": "slack.mention",
            "id": "1",
            "conversation": "c",
            "from": "u",
            "text": "a\u{0}b\u{1b}[2J\r\n\tc \u{1F468}\u{200D}\u{1F469} \u{202E}d",
        })
        .to_string();
        let event = parse_output(&id, &declared(), &raw).unwrap().unwrap();
        assert_eq!(
            event.text,
            "ab[2J\n\tc \u{1F468}\u{200D}\u{1F469} \u{202E}d"
        );
    }

    #[test]
    fn an_error_is_at_most_400_characters_with_its_start_and_end_and_nothing_hidden() {
        assert_eq!(bounded_error("  short\n"), "short");
        assert_eq!(
            bounded_error("a\u{0}b\u{1b}[31m\nc\u{202E}d"),
            "a b [31m c d"
        );

        let exact = "é".repeat(MAX_ERROR_CHARS);
        assert_eq!(bounded_error(&exact), exact);

        let long = format!("start-{}-end", "é".repeat(60_000));
        let cut = bounded_error(&long);
        assert_eq!(cut.chars().count(), MAX_ERROR_CHARS);
        assert!(cut.starts_with("start-é"), "{cut}");
        assert!(cut.ends_with("é-end"), "{cut}");
        assert!(cut.contains("é … é"), "{cut}");
    }
}
