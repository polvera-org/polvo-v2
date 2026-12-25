//! `run_action`: an agent runs an action of an extension that its space connected.

use std::cell::Cell;
use std::future::pending;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use tokio::sync::watch;

use super::crab::cancelled;
use super::tools::{Tool, err_out, ok_out};
use crate::extensions::{
    ActionCall, ActionOutcome, connected_actions, connection_for, run_action as run,
};
use crate::spaces::schema::load_and_validate_space;
use crate::types::ActionName;

/// How long a call waits for its place among the actions that run at once, and for its sandbox.
/// A call that waited this long has started nothing, so the agent can safely call again.
const START_LIMIT: Duration = Duration::from_secs(60);

/// How long a call of a Polvo tool may take on Claude Code and Antigravity, which call through the
/// MCP proxy. Antigravity itself waits 180 seconds for a tool, so the proxy gives up here, a little
/// before, and the bridge then stops the call. On Sandcrab, which has no proxy, a call may take the
/// 300 seconds that Sandcrab allows. The longest tool fits in both:
/// `run_action` waits `START_LIMIT`, runs the action's minute and stops its sandbox. Calls of
/// one turn run side by side on every harness, so each has this time for itself.
pub const TOOL_CALL_LIMIT: Duration = Duration::from_secs(170);

pub(super) fn run_action() -> Tool {
    Tool {
        name: "run_action",
        description: "Run an action of an extension that this space connected, such as slack.post. Without `action` it lists the actions, each with its description. Returns what the action answered, when it has ended: that can take two minutes. An action is never run a second time for you: after an error that says it may already have had its effect, check before you call it again.",
        main_agent_only: false,
        in_outside_chats: false,
        input_schema: json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "description": "As listed: `extension.action`. Leave it out to list the actions." },
                "input": { "description": "What the action gets as its input. Its description says what it reads." }
            }
        }),
        run: |call| {
            let extras = &call.extras;
            let (Some(storage), Some(secrets), Some(data_dir), Some(stopped), Some(ran)) = (
                extras.storage,
                extras.secrets,
                extras.data_dir,
                extras.stopped,
                extras.ran_an_action,
            ) else {
                return err_out("runtime_unavailable", "An action needs a turn of a chat");
            };
            let name = match call.input.get("action") {
                Some(Value::String(name)) => name.trim(),
                None | Some(Value::Null) => "",
                Some(_) => {
                    return err_out(
                        "action_failed",
                        "`action` is the name of one action, as text: `extension.action`",
                    );
                }
            };
            if name.is_empty() {
                return match connected_actions(storage, secrets, data_dir, call.space_id) {
                    Ok(actions) => ok_out(json!({ "ok": true, "actions": actions })),
                    Err(err) => err_out("action_failed", &format!("{err:#}")),
                };
            }
            let turn = InTurn {
                stopped,
                ran_an_action: ran,
                start_limit: START_LIMIT,
            };
            let ran = || {
                let name: ActionName = name.parse().map_err(anyhow::Error::msg)?;
                let space = load_and_validate_space(call.space_root, call.space_id)?;
                // The rule of the `action` step: the same refusals, in the same words.
                let connection = connection_for(storage, secrets, data_dir, call.space_id, &name)?;
                let action_call = ActionCall {
                    input: call.input.get("input").cloned().unwrap_or(Value::Null),
                    settings: json!(connection.settings),
                    credentials: connection.credentials,
                    ..ActionCall::default()
                };
                // A tool runs on a thread of its own, which may wait.
                let server = tokio::runtime::Handle::try_current()
                    .context("an action needs the server's runtime")?;
                let network = space.space_yaml.network;
                server.block_on(run_in_turn(data_dir, network, &name, &action_call, turn))
            };
            match ran() {
                Ok(ActionOutcome::Done(answer)) => ok_out(json!({ "ok": true, "answer": answer })),
                Ok(ActionOutcome::Skipped(why)) => ok_out(json!({ "ok": true, "skipped": why })),
                Err(err) => err_out("action_failed", &format!("{err:#}")),
            }
        },
    }
}

/// What a call of an action has of its turn.
#[derive(Clone, Copy)]
pub struct InTurn<'a> {
    /// Turns true or closes when the call must stop: the turn was cancelled or is over, or
    /// nobody waits for the answer any more.
    pub stopped: &'a watch::Receiver<bool>,
    /// Set when the program starts: from then on the turn is not tried again by itself.
    pub ran_an_action: &'a AtomicBool,
    /// How long the call may wait to start.
    pub start_limit: Duration,
}

/// Runs the action until it ends, the turn is cancelled or over, or it has waited
/// `turn.start_limit` without starting. In every case its program and its sandbox are gone
/// when this returns.
pub async fn run_in_turn(
    data_dir: &Path,
    network: bool,
    name: &ActionName,
    call: &ActionCall,
    turn: InTurn<'_>,
) -> Result<ActionOutcome> {
    let start_limit = turn.start_limit;
    let (started, waited_too_long) = (Cell::new(false), Cell::new(false));
    let mut turn_stopped = turn.stopped.clone();
    let stopped = async {
        let too_long = async {
            tokio::time::sleep(start_limit).await;
            if started.get() {
                // It runs, and has its own minute from here.
                pending::<()>().await;
            }
            waited_too_long.set(true);
        };
        // A stop goes first, so that a call that was stopped never says it waited too long.
        tokio::select! {
            biased;
            () = cancelled(&mut turn_stopped) => {}
            () = too_long => {}
        }
    };
    let mark_started = || {
        started.set(true);
        turn.ran_an_action.store(true, Ordering::Relaxed);
        Ok(())
    };
    let ran = run(data_dir, network, name, call, mark_started, stopped).await;
    if waited_too_long.get() {
        bail!(
            "{name} did not start: it waited {} seconds for its turn among the actions that \
             run, and for its sandbox. Nothing was run, so you can call it again",
            start_limit.as_secs()
        );
    }
    ran
}
