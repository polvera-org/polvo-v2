//! `open_workbench` and `remove_workbench`: an agent gets a sandbox on one of the owner's other
//! computers.

use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, bail};
use rustix::process::getuid;
use serde_json::{Value, json};
use tokio::io::{AsyncWriteExt, DuplexStream};
use tokio::runtime::Handle;
use tokio::sync::watch;
use tokio::time::timeout;

use super::TurnRequest;
use super::crab::{CrabRuntimeServices, cancelled, home_of};
use super::tools::{ScopedToolOutcome, Tool, ToolCall, err_out, is_outside_chat, ok_out};
use crate::arms::{ConnectedArms, Opened, SSH_PORT, WorkbenchId};
use crate::sandbox::AnsweredPort;
use crate::spaces::schema::load_and_validate_space;
use crate::types::ArmId;

/// How long a call waits for the arm, and then for the list in its answer. Together they fit in
/// `TOOL_CALL_LIMIT`.
const WORK_LIMIT: Duration = Duration::from_secs(140);
const LIST_LIMIT: Duration = Duration::from_secs(15);
/// The only user of the image of a turn's sandbox, besides those of the system.
const IMAGE_USER: u32 = 1000;

pub(super) fn open_workbench() -> Tool {
    Tool {
        name: "open_workbench",
        description: "Open a workbench: a Linux sandbox on an arm, one of the owner's other computers, to build and check there. A name that this space already has on that arm gives that workbench with its files; any other name makes a new, empty one, and the answer says so. It has 2 CPUs, 4 GB of memory and the network, and no file, project or credential of yours. The answer has the host that `ssh`, `rsync` and `scp` reach it by, with nothing to set up. Programs there end when their SSH connection drops, and a workbench has at most 64 connections at once, and so has a turn, over all its workbenches. It belongs to the space: every agent of the space can use and remove it. Work left in a workbench is not done: copy what counts back into your own folders. A workbench ends, with its files, when the arm restarts. A new one can take two minutes. After an error, open the same name again. The answer lists the space's workbenches on that arm; an arm runs few at once, so remove those that nobody needs.",
        main_agent_only: false,
        in_outside_chats: false,
        input_schema: input_schema(),
        run: |call| {
            let (turn, id) = match target(call) {
                Ok(target) => target,
                Err(refused) => return refused,
            };
            match network_is_on(call) {
                Ok(true) => {}
                Ok(false) => {
                    return err_out(
                        "network_off",
                        "The network of this space is off, and a workbench has it. The owner can turn it on in the space settings.",
                    );
                }
                Err(why) => return err_out("invalid_space", &format!("{why:#}")),
            }
            let host = id.host();
            let opening = turn
                .arms
                .open_workbench(id.clone(), call.agent_id, turn.home.clone());
            let mut answer = match turn.wait(WORK_LIMIT, opening) {
                Ok(opened) => {
                    let (key, value) = way_in(&host, getuid().as_raw());
                    ok_out(json!({
                        "ok": true,
                        "new": opened == Opened::New,
                        "host": host,
                        key: value,
                        "message": match opened {
                            Opened::New => "This workbench is new and empty. If the space had one of this name here, it is gone with its files.",
                            Opened::Existing => "The space had this workbench already. Its files are there.",
                        },
                    }))
                }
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
            match turn.wait(
                WORK_LIMIT,
                turn.arms.remove_workbench(id, turn.home.clone()),
            ) {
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

/// The way from a turn's sandbox to the workbenches of its space. Whose turn it is comes from here
/// and not from what is said on the port. A message from outside can still come while the turn
/// runs, so each connection is checked.
pub(super) fn ssh_port(services: &CrabRuntimeServices, turn: &TurnRequest) -> AnsweredPort {
    let (arms, storage) = (services.arms.clone(), services.storage.clone());
    let (space, chat) = (turn.space_id.clone(), turn.thread_id.clone());
    let answer = move |mut ssh: DuplexStream| {
        let (arms, space) = (arms.clone(), space.clone());
        let outside = is_outside_chat(Some(&storage), &space, Some(&chat));
        tokio::spawn(async move {
            if outside {
                let why = b"A chat with a message from outside has no way to a workbench.\n";
                let _ = ssh.write_all(why).await;
            } else {
                arms.carry_ssh(&space, ssh).await;
            }
        });
    };
    AnsweredPort {
        port: SSH_PORT,
        answer: Arc::new(answer),
    }
}

fn network_is_on(call: &ToolCall<'_>) -> Result<bool> {
    let space = load_and_validate_space(call.space_root, call.space_id)?;
    if let Some(why) = space.error_in("space.yaml") {
        bail!("{why}");
    }
    Ok(space.space_yaml.network)
}

/// What the answer says of the way into the workbench. The sandbox of a turn has the hub's user,
/// and `ssh` does not start as one that the image does not know.
fn way_in(host: &str, hub_user: u32) -> (&'static str, Value) {
    if hub_user != IMAGE_USER {
        let why = format!(
            "`ssh`, `rsync` and `scp` do not work on this hub, because Polvo runs there as the \
             user with id {hub_user} and they need the one with id {IMAGE_USER}: only the owner \
             can change that."
        );
        return ("no_ssh", json!(why));
    }
    let commands = [
        format!("ssh {host} 'cd project && make'"),
        format!("rsync -a ./ {host}:project/"),
        format!("rsync -a {host}:project/dist/ ./dist/"),
    ];
    ("commands", json!(commands))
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
    /// Of the agents of the space. The keys go there.
    home: PathBuf,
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
    let (Some(arms), Some(stopped), Some(data_dir), Ok(server)) = (
        extras.arms,
        extras.stopped,
        extras.data_dir,
        Handle::try_current(),
    ) else {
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
        home: home_of(data_dir, call.space_id),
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

#[cfg(test)]
mod tests {
    use super::way_in;

    #[test]
    fn a_hub_whose_user_the_sandbox_does_not_know_gives_a_reason_and_no_commands() {
        let (key, commands) = way_in("build.1.arm", 1000);
        assert_eq!((key, commands.as_array().unwrap().len()), ("commands", 3));
        assert_eq!(commands[1], "rsync -a ./ build.1.arm:project/");
        let (key, why) = way_in("build.1.arm", 501);
        assert_eq!(key, "no_ssh");
        assert!(why.as_str().unwrap().contains("the user with id 501"));
    }
}
