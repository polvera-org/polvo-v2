//! One agent gives a task to a teammate: the teammate's turn runs in a new chat, and its result
//! comes back to the chat that asked as a `teammate` message that starts one turn.
//!
//! A delegation is a run with a parent (`runs.parent_thread_id`). Nothing else is stored.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Mutex;

use anyhow::{Context, Result, bail};
use tracing::error;

use crate::runtime::team_tools::DelegatedTask;
use crate::spaces::schema::load_and_validate_space;
use crate::storage::{NewMessage, OwedResult, Storage, StorageError, payload_hash};
use crate::turns::{TurnHooks, Turns};
use crate::types::{
    AgentId, MAX_TITLE_LEN, MessageRole, RunId, RunOutcome, SpaceId, Started, ThreadId,
};

/// How many teammates' turns a space runs at once, whichever chats gave them. One more is refused,
/// not queued: the agent that asked delegates it later.
pub const MAX_ACTIVE_DELEGATIONS: usize = 5;

/// The longest result a parent gets, as the handoff of a chat allows.
const MAX_RESULT_CHARS: usize = 12_000;
const START_OMITTED: &str = "[Start omitted. The whole reply is in the teammate's chat.]\n…";

/// What delegation does when a turn ends, and when an agent delegates during its turn.
pub const TURN_HOOKS: TurnHooks = TurnHooks {
    after_turn: |turns, turn| {
        Box::pin(async move {
            let space_id = turn.space_id.clone();
            // A step of a `.plan` run ends here too.
            crate::plans::after_turn(turns.clone(), turn).await;
            // The turn was a teammate's, whose result is now owed, or a parent's that is now free.
            deliver_results(&turns, &space_id);
        })
    },
    delegate,
};

/// A turn for a teammate, and the chat and turn that ask for it.
pub struct TeammateTurn<'a> {
    pub agent: &'a AgentId,
    /// The whole task. Its first line is the title of the new chat.
    pub task: &'a str,
    pub artifact: Option<&'a str>,
    /// The result is delivered to this chat. The turn places the card.
    pub parent: (&'a ThreadId, &'a RunId),
}

/// What `delegate_task` does: checks who asks whom, then starts the teammate's turn.
fn delegate(turns: &Turns, task: DelegatedTask<'_>) -> Result<Started> {
    let storage = &turns.storage;
    let space = storage
        .get_space(task.space_id)?
        .context("space not found")?;
    check_target(
        Path::new(&space.root_path),
        &space.id,
        task.caller,
        task.agent,
    )?;
    if storage.is_delegated_chat(&space.id, task.thread_id)? {
        bail!("a chat that was given a task cannot delegate");
    }
    // Two calls at once must not both take the last place.
    static STARTING: Mutex<()> = Mutex::new(());
    let _one_at_a_time = STARTING.lock().unwrap_or_else(|e| e.into_inner());
    if storage.count_active_delegations(&space.id)? >= MAX_ACTIVE_DELEGATIONS {
        // True for a chat with no teammate of its own too: no result will come to wake it.
        bail!("{MAX_ACTIVE_DELEGATIONS} teammates are working in this space. Delegate this later.");
    }
    let turn = TeammateTurn {
        agent: task.agent,
        task: task.task,
        artifact: task.artifact,
        parent: (task.thread_id, task.run_id),
    };
    start_teammate_turn(turns, &space.id, turn)
}

/// An agent delegates to the agents in its `delegates`, and to itself.
fn check_target(root: &Path, space_id: &SpaceId, caller: &AgentId, agent: &AgentId) -> Result<()> {
    let agents = load_and_validate_space(root, space_id)?.agents;
    if !agents.iter().any(|a| a.id == *agent) {
        bail!("missing agent `{agent}`");
    }
    let caller_detail = agents.iter().find(|a| a.id == *caller);
    let delegates = caller_detail.map(|a| a.delegates.as_slice()).unwrap_or(&[]);
    if agent != caller && !delegates.contains(agent) {
        bail!("agent `{caller}` cannot delegate to `{agent}`");
    }
    Ok(())
}

/// Starts a teammate's turn in a new chat. Returns as soon as the run is queued.
pub fn start_teammate_turn(
    turns: &Turns,
    space_id: &SpaceId,
    turn: TeammateTurn<'_>,
) -> Result<Started> {
    let (parent_thread_id, _) = turn.parent;
    let thread = turns
        .storage
        .create_thread(space_id, turn.agent, &title_of(turn.task))?;
    let prompt = task_prompt(turn.task, turn.artifact);
    let request_id = format!("delegation:{}", thread.id).into();
    // The task comes from the chat that gave it, not from the owner.
    let message = NewMessage {
        role: MessageRole::Teammate,
        from_thread_id: Some(parent_thread_id),
        step_outcome: None,
        delegated_by: Some(turn.parent),
        text: &prompt,
    };
    let queued = turns
        .storage
        .enqueue(
            space_id,
            "delegation",
            &request_id,
            &thread.id,
            message,
            &payload_hash(&prompt),
        )
        .map_err(|e| anyhow::anyhow!("failed to queue the teammate's turn: {e:?}"))?;
    let run_id = queued.ack.run_id.clone();
    turns.start(space_id, &thread.id, prompt, queued);
    Ok(Started {
        thread_id: thread.id,
        run_id,
    })
}

/// What the teammate reads. The overview and the other agents see the start of it.
fn task_prompt(task: &str, artifact: Option<&str>) -> String {
    let mut out = format!("{}\n", task.trim());
    if let Some(artifact) = artifact.map(str::trim).filter(|s| !s.is_empty()) {
        out.push_str(&format!("\nExpected artifact:\n{artifact}\n"));
    }
    out.push_str(
        "\nThis is an independent delegated conversation. Use your own assignments. \
Do not expect the parent history, credentials, or mounts.\n",
    );
    out
}

/// The title of the teammate's chat: the task's first line, cut to fit.
fn title_of(task: &str) -> String {
    let line = task
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or(task);
    if line.len() <= MAX_TITLE_LEN {
        return line.to_string();
    }
    let mut end = MAX_TITLE_LEN - '…'.len_utf8();
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", line[..end].trim_end())
}

/// How a run ended and what the chat that asked should read: the run's error if it failed, then
/// the last thing the agent said in that run, or what happened when it said nothing.
pub fn result_of(
    storage: &Storage,
    space_id: &SpaceId,
    run_id: &RunId,
) -> Result<(RunOutcome, String)> {
    let end = storage
        .get_run_end(space_id, run_id)?
        .with_context(|| format!("run {run_id} has not ended"))?;
    let error = end
        .error
        .map(|e| format!("Error ({}): {}", e.code, e.message));
    let text = result_text(error.as_deref(), end.reply.trim(), MAX_RESULT_CHARS);
    let text = match end.outcome {
        _ if !text.is_empty() => text,
        RunOutcome::Succeeded => "Finished without a reply.".to_string(),
        RunOutcome::Cancelled => "Stopped before it replied.".to_string(),
        _ => "Failed before it replied.".to_string(),
    };
    Ok((end.outcome, text))
}

/// The error first, then the reply. Over `max` characters the reply loses its start: an agent
/// concludes at the end.
fn result_text(error: Option<&str>, reply: &str, max: usize) -> String {
    let error = error.map(|e| format!("{e}\n")).unwrap_or_default();
    let room = max.saturating_sub(error.chars().count());
    let count = reply.chars().count();
    if count <= room {
        return format!("{error}{reply}").trim().to_string();
    }
    let keep = room.saturating_sub(START_OMITTED.chars().count());
    let tail: String = reply.chars().skip(count - keep).collect();
    format!("{error}{START_OMITTED}{tail}")
}

/// Delivers every result of the space that is owed to a chat that is free. A result for a busy
/// chat stays owed: the end of that chat's turn calls this again. So does a start of the server.
pub fn deliver_results(turns: &Turns, space_id: &SpaceId) {
    let owed = turns.storage.list_owed_results(space_id);
    let owed = owed.unwrap_or_else(|err| {
        error!(error = %err, %space_id, "failed to list the results owed to chats");
        Vec::new()
    });
    // A chat gets its results in the order the teammates ended, oldest first. Once it is busy,
    // its later results wait, even if its turn ends before this loop reaches them.
    let mut busy = HashSet::new();
    for owed in &owed {
        if busy.contains(&owed.parent_thread_id) {
            continue;
        }
        match deliver(turns, space_id, owed) {
            Ok(true) => _ = busy.insert(&owed.parent_thread_id),
            Ok(false) => {}
            Err(err) => {
                error!(error = %err, run_id = %owed.run_id, "failed to deliver a teammate's result")
            }
        }
    }
}

/// One result starts one turn. Returns whether the chat is busy now, with this turn or another.
/// A result whose message was already sent before a stop of the server starts none: its turn is
/// over, so it does not make the chat busy.
fn deliver(turns: &Turns, space_id: &SpaceId, owed: &OwedResult) -> Result<bool> {
    let storage = &turns.storage;
    let (outcome, text) = result_of(storage, space_id, &owed.run_id)?;
    // The chat shows what the teammate said; the agent gets it inside a prompt that says what to do.
    let message = NewMessage {
        role: MessageRole::Teammate,
        from_thread_id: Some(&owed.thread_id),
        step_outcome: Some(outcome),
        delegated_by: None,
        text: &text,
    };
    // One request per run: after a crash between the message and the mark, this sends no second one.
    let request_id = format!("delegation-result:{}", owed.run_id).into();
    let parent = &owed.parent_thread_id;
    let hash = payload_hash(&owed.run_id);
    match storage.enqueue(space_id, "delegation", &request_id, parent, message, &hash) {
        Ok(queued) => {
            storage.mark_result_delivered(&owed.run_id)?;
            let started = !queued.replayed;
            let prompt = result_prompt(owed, outcome, &text);
            turns.start(space_id, parent, prompt, queued);
            Ok(started)
        }
        Err(StorageError::RunActive { .. }) => Ok(true),
        // The chat that asked was deleted.
        Err(StorageError::ThreadNotFound) => {
            storage.mark_result_delivered(&owed.run_id)?;
            Ok(false)
        }
        Err(err) => bail!("failed to queue the parent's turn: {err:?}"),
    }
}

fn result_prompt(owed: &OwedResult, outcome: RunOutcome, text: &str) -> String {
    format!(
        "A teammate finished a task you delegated.\n\n\
         Teammate: {}\n\
         Task: {}\n\
         Outcome: {}\n\
         Result: {text}\n\n\
         Verify the outcome against the owner's request. \
         Do not present a failure as success.",
        owed.agent_id,
        owed.title,
        outcome.as_str(),
    )
}

#[cfg(test)]
mod tests {
    use super::{START_OMITTED, result_text, task_prompt, title_of};

    #[test]
    fn a_result_that_fits_is_whole_with_its_error_first() {
        assert_eq!(result_text(None, "done", 100), "done");
        assert_eq!(result_text(Some("Error (x): y"), "", 100), "Error (x): y");
        assert_eq!(
            result_text(Some("Error (x): y"), "part", 100),
            "Error (x): y\npart"
        );
    }

    #[test]
    fn a_long_result_keeps_its_error_and_its_end() {
        let reply = format!(
            "{}The conclusion. A question for the owner?",
            "ação ".repeat(100)
        );
        let text = result_text(Some("Error (x): y"), &reply, 120);
        assert!(
            text.starts_with(&format!("Error (x): y\n{START_OMITTED}")),
            "{text}"
        );
        assert!(text.ends_with("The conclusion. A question for the owner?"));
        assert!(text.chars().count() <= 120, "{}", text.chars().count());
    }

    #[test]
    fn the_title_is_the_first_line_of_the_task_cut_to_fit() {
        assert_eq!(
            title_of("\n  Review PR 12  \nLook at the tests."),
            "Review PR 12"
        );
        let long = title_of(&"ação ".repeat(100));
        assert!(long.len() <= 200 && long.ends_with('…'), "{long}");
    }

    #[test]
    fn the_teammate_reads_the_whole_task_and_what_to_hand_back() {
        let prompt = task_prompt("Review PR 12\nLook at the tests.", Some("A verdict"));
        assert!(
            prompt
                .starts_with("Review PR 12\nLook at the tests.\n\nExpected artifact:\nA verdict\n")
        );
        assert!(prompt.contains("This is an independent delegated conversation."));
    }
}
