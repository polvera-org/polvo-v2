//! One call of an action: a program of an extension, in a sandbox of its own.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use sandcrab_sdk::MountMode;
use serde::Serialize;
use serde_json::Value;

use super::load;
use crate::sandbox::{JobSandbox, SandboxEnvironment};
use crate::types::ActionName;

/// How long an action may run.
pub const TIME_LIMIT: Duration = Duration::from_secs(60);
/// How much an action may print.
pub const MAX_OUTPUT_BYTES: usize = 1024 * 1024;
/// Where the action finds its extension's folder. It starts there.
const GUEST_DIR: &str = "/extension";
/// How much of what a failed action wrote to stderr is kept.
const MAX_ERROR_CHARS: usize = 400;

/// What an action reads on stdin, as one JSON object. A program ignores the keys it does not
/// know, so more can come.
#[derive(Debug, Default, Serialize)]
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

/// How an action answered.
#[derive(Debug, PartialEq)]
pub enum ActionOutcome {
    /// The JSON that it printed.
    Done(Value),
    /// It printed `{"skip": "<why>"}`: there was nothing for it to do.
    Skipped(String),
}

/// Runs an action once, in a fresh sandbox that holds the extension's folder, read-only, and
/// nothing of a space. `network` is the network setting of the space that calls.
///
/// An action that fails or is stopped may already have had its effect. This never tries again.
pub async fn run_action(
    data_dir: &Path,
    network: bool,
    name: &ActionName,
    call: &ActionCall,
) -> Result<ActionOutcome> {
    let extension = load(data_dir, &name.extension)?;
    let Some(program) = extension.manifest.actions.get(name.action()) else {
        bail!("extension {} has no action {name}", name.extension);
    };
    let argv: Vec<&str> = program.run.iter().map(String::as_str).collect();
    let input = serde_json::to_string(call)?;
    let mut env = SandboxEnvironment::new(network);
    env.default_cwd = GUEST_DIR.to_string();
    env.mount(&extension.dir, GUEST_DIR, MountMode::ReadOnly);

    let sandbox = JobSandbox::start(data_dir, env).await?;
    let printed = tokio::time::timeout(TIME_LIMIT, printed_by(&sandbox, &argv, input)).await;
    sandbox.stop().await;
    let secrets: Vec<&str> = call.credentials.values().map(String::as_str).collect();
    let printed = match printed {
        // Masked before it is read, so that no secret comes back inside the JSON.
        Ok(Ok(printed)) => mask(&printed, &secrets),
        Ok(Err(err)) => bail!("{name} failed: {}", mask(&format!("{err:#}"), &secrets)),
        Err(_) => bail!(
            "{name} ran longer than {} seconds and was stopped. It may already have had its effect",
            TIME_LIMIT.as_secs()
        ),
    };
    let answer = serde_json::from_str(&printed)
        .with_context(|| format!("{name} did not answer with JSON"))?;
    Ok(match answer {
        Value::Object(map) if map.len() == 1 && map.get("skip").is_some_and(Value::is_string) => {
            ActionOutcome::Skipped(map["skip"].as_str().unwrap_or_default().to_string())
        }
        answer => ActionOutcome::Done(answer),
    })
}

/// Gives the program its input and collects what it prints. Dropping this stops the program.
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
            bail!("it printed more than 1 MiB and was stopped. It may already have had its effect");
        }
    }
    let end = program.end().await;
    if !end.success {
        let error = end.error.trim();
        let start = error.char_indices().rev().nth(MAX_ERROR_CHARS - 1);
        match &error[start.map_or(0, |(at, _)| at)..] {
            "" => bail!("it ended with an error and said nothing"),
            error => bail!("{error}"),
        }
    }
    String::from_utf8(printed).context("it printed text that is not UTF-8")
}

/// Replaces every secret in `text`. The longest first: one secret can hold another.
fn mask(text: &str, secrets: &[&str]) -> String {
    let mut secrets: Vec<&str> = secrets.iter().copied().filter(|s| !s.is_empty()).collect();
    secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
    let mut text = text.to_string();
    for secret in secrets {
        text = text.replace(secret, "***");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::mask;

    #[test]
    fn every_secret_is_masked_and_the_longest_first() {
        assert_eq!(
            mask("a xoxb-1 b xoxb-12", &["xoxb-1", "xoxb-12", ""]),
            "a *** b ***"
        );
        assert_eq!(mask("nothing here", &[]), "nothing here");
    }
}
