//! `open_workbench` and `remove_workbench`: an agent gets a sandbox on one of the owner's other
//! computers.

use std::future::Future;
use std::time::Duration;

use anyhow::Result;
use serde_json::{Value, json};
use tokio::runtime::Handle;
use tokio::sync::watch;
use tokio::time::timeout;

use super::crab::cancelled;
use super::tools::{ScopedToolOutcome, Tool, ToolCall, err_out, ok_out};
use crate::arms::{ConnectedArms, Opened, WorkbenchId};
use crate::types::ArmId;

/// How long a call waits for the arm, and then for the list in its answer. Together they fit in
/// `TOOL_CALL_LIMIT`.
const WORK_LIMIT: Duration = Duration::from_secs(140);
const LIST_LIMIT: Duration = Duration::from_secs(15);

pub(super) fn open_workbench() -> Tool {
    Tool {
        name: "open_workbench",
        description: "Open a workbench: a Linux sandbox on an arm, one of the owner's other computers, to build and check there. A name that this space already has on that arm gives that workbench with its files; any other name makes a new, empty one, and the answer says so. It has 2 CPUs, 4 GB of memory and the network, and no file, project or credential of yours. It belongs to the space: every agent of the space can use and remove it. Work left in a workbench is not done: copy what counts back into your own folders. A workbench ends, with its files, when the arm restarts. A new one can take two minutes. After an error, open the same name again: that never makes a second one while the first is on its way. The answer lists the space's workbenches on that arm; an arm runs few at once, so remove those that nobody needs.",
        main_agent_only: false,
        in_outside_chats: false,
        input_schema: input_schema(),
        run: |call| {
            let (turn, id) = match target(call) {
                Ok(target) => target,
                Err(refused) => return refused,
            };
            let opening = turn.arms.open_workbench(id.clone(), call.agent_id);
            let mut answer = match turn.wait(WORK_LIMIT, opening) {
                Ok(opened) => ok_out(json!({
                    "ok": true,
                    "new": opened == Opened::New,
                    "message": match opened {
                        Opened::New => "This workbench is new and empty. If the space had one of this name here, it is gone with its files.",
                        Opened::Existing => "The space had this workbench already. Its files are there.",
                    },
                })),
                Err(why) => err_out("workbench_failed", &why),
            };
            let listing = turn.arms.workbenches(&id.arm, &id.space);
            if let Ok(names) = turn.wait(LIST_LIMIT, listing) {
                answer.output["workbenches"] = json!(names);
            }
            answer
        },
    }
}

pub(super) fn remove_workbench() -> Tool {
    Tool {
        name: "remove_workbench",
        description: "Remove a workbench of this space from an arm, with all its files and what runs in it. It can be one that another agent of the space opened and still uses.",
        main_agent_only: false,
        in_outside_chats: false,
        input_schema: input_schema(),
        run: |call| {
            let (turn, id) = match target(call) {
                Ok(target) => target,
                Err(refused) => return refused,
            };
            match turn.wait(WORK_LIMIT, turn.arms.remove_workbench(id)) {
                Ok(true) => ok_out(json!({ "ok": true, "removed": true })),
                Ok(false) => ok_out(json!({
                    "ok": true,
                    "removed": false,
                    "message": "The space has no workbench of this name on that arm.",
                })),
                Err(why) => err_out("workbench_failed", &why),
            }
        },
    }
}

fn input_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "arm": { "type": "string", "description": "The arm's name, as your instructions list it" },
            "name": { "type": "string", "description": "The workbench's name: lowercase letters, digits and dashes" }
        },
        "required": ["arm", "name"]
    })
}

/// What a call has of the server and of its turn.
struct InTurn<'a> {
    arms: &'a ConnectedArms,
    stopped: &'a watch::Receiver<bool>,
    server: Handle,
}

impl InTurn<'_> {
    /// Waits for the arm on the tool's own thread, until the turn is stopped at most. What the arm
    /// does goes on in both cases.
    fn wait<T>(
        &self,
        limit: Duration,
        working: impl Future<Output = Result<T>>,
    ) -> Result<T, String> {
        let mut stopped = self.stopped.clone();
        self.server.block_on(async {
            tokio::select! {
                done = timeout(limit, working) => match done {
                    Ok(done) => done.map_err(|why| format!("{why:#}")),
                    Err(_) => Err(format!(
                        "The arm did not finish in {} seconds and still works on it. Call this \
                         tool again with the same name to see how it ended.",
                        limit.as_secs()
                    )),
                },
                () = cancelled(&mut stopped) => Err("The turn was stopped.".to_string()),
            }
        })
    }
}

/// The workbench that a call names, in the space of its turn. Nothing has gone to an arm yet.
fn target<'a>(call: &ToolCall<'a>) -> Result<(InTurn<'a>, WorkbenchId), ScopedToolOutcome> {
    let extras = &call.extras;
    let (Some(arms), Some(stopped), Ok(server)) =
        (extras.arms, extras.stopped, Handle::try_current())
    else {
        return Err(err_out(
            "runtime_unavailable",
            "A workbench needs a turn of a chat",
        ));
    };
    let text = |key: &str| {
        let text = call.input[key].as_str();
        text.ok_or_else(|| format!("`{key}` is needed, as text."))
    };
    let id = || {
        Ok(WorkbenchId {
            name: text("name")?.parse()?,
            arm: arm_called(arms, text("arm")?)?,
            space: call.space_id.clone(),
        })
    };
    let turn = InTurn {
        arms,
        stopped,
        server,
    };
    id().map(|id| (turn, id))
        .map_err(|why: String| err_out("invalid_workbench", &why))
}

/// Two arms can have one name, and then nobody but the owner knows which is meant.
fn arm_called(arms: &ConnectedArms, name: &str) -> Result<ArmId, String> {
    let arms = arms.list().map_err(|why| format!("{why:#}"))?;
    let mut called = arms.into_iter().filter(|arm| arm.name == name);
    match (called.next(), called.next()) {
        (Some(arm), None) => Ok(arm.id),
        (Some(_), Some(_)) => Err(
            "More than one arm has this name. The owner can remove one in Settings and join it \
             again with another name."
                .to_string(),
        ),
        (None, _) => Err("The hub has no arm of this name.".to_string()),
    }
}
