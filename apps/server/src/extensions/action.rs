//! One call of an action: a program of an extension, in a sandbox of its own.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use futures_util::FutureExt;
use sandcrab_sdk::MountMode;
use serde::Serialize;
use serde_json::Value;
use tokio::sync::Semaphore;

use super::{ActionProgram, Extension, load, needed};
use crate::sandbox::{JobSandbox, Program, SandboxEnvironment};
use crate::types::ActionName;

/// How long an action may run.
const TIME_LIMIT: Duration = Duration::from_secs(60);
/// How large the `input` of a call may be, as JSON: the size of a workflow file, which holds the
/// input of an `action` step. One limit for a step and for an agent's call.
const MAX_INPUT_BYTES: usize = 64 * 1024;
/// How much an action may print.
const MAX_OUTPUT_BYTES: usize = 1024 * 1024;
/// Where the action finds its extension's folder. It starts there.
const GUEST_DIR: &str = "/extension";
/// How much of the error of a failed action is kept: its end.
const MAX_ERROR_CHARS: usize = 400;
/// A secret shorter than this is not masked. Stars for every `e` or `42` would ruin each answer
/// and still show where the secret was, and text that short is no secret to keep.
const MIN_MASKED_CHARS: usize = 4;

/// How many actions run at once, in the whole server. Each is a sandbox, and a workflow can
/// have a hundred steps ready together: a small computer has 3 CPUs and 4 GB, and agents work
/// on it too.
const MAX_RUNNING_ACTIONS: usize = 2;
static RUNNING_ACTIONS: Semaphore = Semaphore::const_new(MAX_RUNNING_ACTIONS);

/// What an action reads on stdin, as one JSON object. A program ignores the keys it does not
/// know, so more can come.
#[derive(Default, Serialize)]
pub struct ActionCall {
    /// What the agent passed, or the step's `input`.
    pub input: Value,
    /// What started the run, if an event did.
    pub event: Value,
    /// The output of the steps before it, by step.
    pub results: BTreeMap<String, String>,
    /// The extension's settings in this space.
    pub settings: Value,
    /// The extension's secrets in this space. They are masked in what the action prints.
    pub credentials: BTreeMap<String, String>,
}

/// Without the secrets, so that a log of a call never holds one.
impl fmt::Debug for ActionCall {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ActionCall")
            .field("input", &self.input)
            .field("event", &self.event)
            .field("results", &self.results)
            .field("settings", &self.settings)
            .field("credentials", &self.credentials.keys().collect::<Vec<_>>())
            .finish()
    }
}

/// How an action answered.
#[derive(Debug, PartialEq)]
pub enum ActionOutcome {
    /// The JSON that it printed.
    Done(Value),
    /// It printed `{"skip": "<why>"}`: there was nothing for it to do.
    Skipped(String),
}

/// The extension of an action and its program, if the action can run with `credentials`.
/// Refuses an action that the extension does not have, and a call without one of the
/// extension's credentials: the space is not connected then.
///
/// `run_action` asks this before anything starts. Who starts later, as a workflow does, asks it
/// first too, and so refuses with the same words.
pub fn runnable_action(
    data_dir: &Path,
    name: &ActionName,
    credentials: &BTreeMap<String, String>,
) -> Result<(Extension, ActionProgram)> {
    let mut extension = load(data_dir, &name.extension)?;
    let Some(program) = extension.manifest.actions.remove(name.action()) else {
        bail!("extension {} has no action {name}", name.extension);
    };
    if let Some(needed) = needed(&extension.manifest, credentials) {
        bail!(
            "{needed} for the extension {}. The owner gives it in the settings",
            name.extension
        );
    }
    Ok((extension, program))
}

/// Runs an action once, in a fresh sandbox that holds the extension's folder, read-only, and
/// nothing of a space. `network` is the network setting of the space that calls.
///
/// At most two actions run at once: this waits for its turn first, and nobody is refused. The
/// wait and the start of the sandbox are no part of the action's minute.
///
/// `started` is called once, when the sandbox is up and the program starts next, so who must
/// know that an action may have had its effect writes it down there. If it fails, the program
/// does not start.
///
/// When `stopped` ends, the action is stopped. In every case the program and the sandbox are
/// gone when this returns, so do not drop it to stop it: a dropped sandbox goes a moment later.
///
/// An action that fails or is stopped may already have had its effect. This never tries again.
pub async fn run_action(
    data_dir: &Path,
    network: bool,
    name: &ActionName,
    call: &ActionCall,
    started: impl FnOnce() -> Result<()>,
    stopped: impl Future<Output = ()>,
) -> Result<ActionOutcome> {
    if call.input.to_string().len() > MAX_INPUT_BYTES {
        bail!("the input of {name} is larger than 64 KiB");
    }
    let (extension, program) = runnable_action(data_dir, name, &call.credentials)?;
    let argv: Vec<&str> = program.run.iter().map(String::as_str).collect();
    let input = serde_json::to_string(call)?;
    let mut env = SandboxEnvironment::new(network);
    env.default_cwd = GUEST_DIR.to_string();
    env.mount(&extension.dir, GUEST_DIR, MountMode::ReadOnly);
    let secrets: Vec<&str> = call.credentials.values().map(String::as_str).collect();

    tokio::pin!(stopped);
    // In both choices a stop goes first: one that is already there starts nothing.
    let _slot = tokio::select! {
        biased;
        () = &mut stopped => bail!("{name} was stopped before it started"),
        slot = RUNNING_ACTIONS.acquire() => slot.expect("the semaphore is never closed"),
    };
    let sandbox = JobSandbox::start(data_dir, env).await?;
    let printed = async {
        // Stopped while the sandbox started.
        if stopped.as_mut().now_or_never().is_some() {
            bail!("{name} was stopped before it started");
        }
        started()?;
        let mut program = sandbox.spawn(&argv)?;
        let printed = tokio::select! {
            biased;
            () = &mut stopped => Err(anyhow!(
                "{name} was stopped. It may already have had its effect"
            )),
            printed = tokio::time::timeout(TIME_LIMIT, printed_by(&mut program, input)) => {
                match printed {
                    Ok(printed) => printed.map_err(|err| {
                        anyhow!("{name} failed: {}", error_text(&format!("{err:#}"), &secrets))
                    }),
                    Err(_) => Err(anyhow!(
                        "{name} ran longer than {} seconds and was stopped. It may already have \
                         had its effect",
                        TIME_LIMIT.as_secs()
                    )),
                }
            }
        };
        program.stop().await;
        printed
    };
    let printed = printed.await;
    sandbox.stop().await;
    // Read first and masked after: in the text that was printed, JSON may write a secret in
    // another way (a line break as `\n`), and stars in it could change what the answer means.
    let answer = serde_json::from_str(&printed?)
        .with_context(|| format!("{name} did not answer with JSON"))?;
    Ok(match answer {
        Value::Object(map) if map.len() == 1 && map.get("skip").is_some_and(Value::is_string) => {
            let why = map["skip"].as_str().unwrap_or_default();
            ActionOutcome::Skipped(mask(why, &secrets))
        }
        answer => ActionOutcome::Done(mask_json(answer, &secrets)),
    })
}

/// Gives the program its input and collects what it prints, until it ends.
async fn printed_by(program: &mut Program, input: String) -> Result<String> {
    if let Some(stdin) = program.input.take() {
        // A program that has ended reads nothing, and its end says why.
        let _ = stdin.send(input);
    }
    let mut printed = Vec::new();
    while let Some(chunk) = program.output.recv().await {
        printed.extend(chunk);
        if printed.len() > MAX_OUTPUT_BYTES {
            bail!("it printed more than 1 MiB and was stopped. It may already have had its effect");
        }
    }
    let end = program.end().await;
    if !end.success {
        // All that is left of its stderr, whole: `error_text` must see how long it was before
        // it masks, trims and cuts it.
        if end.error.trim().is_empty() {
            bail!("it ended with an error and said nothing");
        }
        bail!("{}", end.error);
    }
    String::from_utf8(printed).context("it printed text that is not UTF-8")
}

/// The answer with every secret masked: in each text, each key and each number.
fn mask_json(answer: Value, secrets: &[&str]) -> Value {
    match answer {
        Value::String(text) => Value::String(mask(&text, secrets)),
        Value::Number(number) => {
            let text = number.to_string();
            match mask(&text, secrets) {
                masked if masked == text => Value::Number(number),
                masked => Value::String(masked),
            }
        }
        Value::Array(items) => {
            let items = items.into_iter().map(|item| mask_json(item, secrets));
            Value::Array(items.collect())
        }
        Value::Object(map) => {
            let map = map
                .into_iter()
                .map(|(key, value)| (mask(&key, secrets), mask_json(value, secrets)));
            Value::Object(map.collect())
        }
        other => other,
    }
}

/// What is kept of an error: masked, then without the space around it, and then its last
/// characters.
///
/// A long error may have lost its start before it came here: the sandbox keeps only the end of
/// stderr. Such a cut can go through a secret, so the end of a secret at the start of a long
/// error is masked too. Long is measured before the trim: the space at the end of stderr counts
/// for the cut of the sandbox.
fn error_text(error: &str, secrets: &[&str]) -> String {
    let mut found = places(error, secrets);
    if error.chars().count() > MAX_ERROR_CHARS {
        let ends = secrets.iter().flat_map(|secret| {
            let from = secret.char_indices().skip(1).map(|(at, _)| at);
            from.map(|at| &secret[at..])
        });
        let longest = ends
            .filter(|end| is_masked(end) && error.starts_with(end))
            .map(str::len)
            .max();
        found.extend(longest.map(|len| (0, len)));
    }
    let masked = masked_at(error, found);
    let masked = masked.trim();
    let start = masked.char_indices().rev().nth(MAX_ERROR_CHARS - 1);
    masked[start.map_or(0, |(at, _)| at)..].to_string()
}

/// Replaces every secret in `text` with stars.
fn mask(text: &str, secrets: &[&str]) -> String {
    masked_at(text, places(text, secrets))
}

fn is_masked(secret: &str) -> bool {
    secret.chars().count() >= MIN_MASKED_CHARS
}

/// Where the secrets are in `text`, as byte ranges. Every place of every secret, also where
/// two overlap, so that no part of one is left beside the stars of another.
fn places(text: &str, secrets: &[&str]) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    for secret in secrets.iter().filter(|secret| is_masked(secret)) {
        let mut from = 0;
        while let Some(at) = text[from..].find(secret) {
            let start = from + at;
            found.push((start, start + secret.len()));
            from = start + text[start..].chars().next().map_or(1, char::len_utf8);
        }
    }
    found
}

/// `text` with one `***` for each run of ranges that touch. The stars are written once and
/// never searched again.
fn masked_at(text: &str, mut found: Vec<(usize, usize)>) -> String {
    found.sort_unstable();
    let mut masked = String::with_capacity(text.len());
    let mut written = 0;
    let mut found = found.into_iter().peekable();
    while let Some((start, mut end)) = found.next() {
        while let Some((_, next_end)) = found.next_if(|(next, _)| *next <= end) {
            end = end.max(next_end);
        }
        masked.push_str(&text[written..start]);
        masked.push_str("***");
        written = end;
    }
    masked.push_str(&text[written..]);
    masked
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn every_secret_is_masked_also_where_two_overlap() {
        assert_eq!(
            mask("a xoxb-1 b xoxb-12", &["xoxb-1", "xoxb-12", ""]),
            "a *** b ***"
        );
        assert_eq!(mask("nothing here", &[]), "nothing here");
        // No end of the second secret is left after the stars of the first.
        assert_eq!(mask("<abcdefgh>", &["abcde", "defgh"]), "<***>");
        assert_eq!(mask("<aaaaa>", &["aaaa"]), "<***>");
        // Stars are not masked again, and a secret is not found across them.
        assert_eq!(
            mask("ab1234cd ***", &["1234", "abcd", "***"]),
            "ab***cd ***"
        );
        assert_eq!(mask("é1234é", &["1234"]), "é***é");
    }

    #[test]
    fn a_secret_under_four_characters_is_not_masked() {
        assert_eq!(
            mask("the end, yes", &["e", "\"", "yes", "ýés"]),
            "the end, yes"
        );
        assert_eq!(mask("ýésß", &["ýésß"]), "***");
    }

    #[test]
    fn an_answer_is_masked_in_its_texts_keys_and_numbers() {
        let answer = json!({
            "pin 123456": [123456, 1234567, 12345, true, null],
            "deep": { "list": ["token: 123456", "true"] },
        });
        assert_eq!(
            mask_json(answer, &["123456", "true"]),
            json!({
                "pin ***": ["***", "***7", 12345, true, null],
                "deep": { "list": ["token: ***", "***"] },
            })
        );
    }

    #[test]
    fn an_error_is_masked_before_its_end_is_kept() {
        let secrets = ["xoxb-secret"];
        assert_eq!(error_text("bad xoxb-secret", &secrets), "bad ***");
        // The cut would go through the secret and keep `ecret`.
        let long = format!("xoxb-secret{}", "x".repeat(MAX_ERROR_CHARS - 5));
        let kept = error_text(&long, &secrets);
        assert_eq!(kept, format!("***{}", "x".repeat(MAX_ERROR_CHARS - 5)));

        // The sandbox already cut it, through the secret, and the rest is short after masking.
        let cut_before = format!("-secret {}", "xoxb-secret ".repeat(40));
        let kept = error_text(&cut_before, &secrets);
        assert_eq!(kept, format!("***{}", " ***".repeat(40)));
        // The same cut, and so much space after it that little is left when it is trimmed.
        let cut_before = format!("-secret is wrong{}", "\n".repeat(MAX_ERROR_CHARS));
        assert_eq!(error_text(&cut_before, &secrets), "*** is wrong");
        // A short error is whole: its start is no end of a secret.
        assert_eq!(error_text("-secret is wrong", &secrets), "-secret is wrong");
    }
}
