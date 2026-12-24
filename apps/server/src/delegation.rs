//! One agent gives a task to a teammate: the teammate's turn runs in a new chat, and its result
//! comes back to the chat that asked as a `teammate` message that starts one turn.
//!
//! A delegation is a run with a parent (`runs.parent_thread_id`). Nothing else is stored.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Mutex;

use anyhow::{Context, Result, bail};
use tracing::error;
use uuid::Uuid;

use crate::runtime::team_tools::DelegatedTask;
use crate::spaces::schema::load_and_validate_space;
use crate::storage::{
    NewMessage, OwedResult, Storage, StorageError, TEAMMATE_CALLER, payload_hash,
};
use crate::turns::Turns;
use crate::types::{
    AgentId, MessageRole, OutsideSource, RequestId, RunId, RunOutcome, SpaceId, Started, ThreadId,
};

/// How many teammates' turns a space runs at once, whichever chats or workflows gave them.
pub const MAX_ACTIVE_TEAMMATE_TURNS: usize = 5;
/// How many of those may be about something from outside Polvo: the owner's own work always finds
/// the others. The runs of events in a space are no more than this either.
pub const MAX_OUTSIDE_TURNS: usize = 2;

/// The longest title of a teammate's chat, in UTF-8 bytes.
const MAX_TITLE_LEN: usize = 200;
/// The longest result a parent gets, as the handoff of a chat allows.
pub const MAX_RESULT_CHARS: usize = 12_000;
/// What stands before the end of a teammate's reply that was too long.
pub const START_OMITTED: &str = "[Start omitted. The whole reply is in the teammate's chat.]\n…";

/// What whoever waits for a teammate's turn says when the turn is not there any more.
pub const TURN_GONE: &str = "its turn is gone: its chat was deleted";

/// A turn for a teammate.
pub struct TeammateTurn<'a> {
    pub agent: &'a AgentId,
    /// The whole task, without the text from `outside`. Its first line is the title of the new
    /// chat.
    pub task: &'a str,
    /// What the task is about, when that came from outside Polvo.
    pub outside: Option<OutsideText<'a>>,
    pub artifact: Option<&'a str>,
    /// The chat that gives the task: the teammate's chat shows it as the sender.
    pub from_thread_id: &'a ThreadId,
    /// With a parent, the result is delivered to that chat, and that turn places the card.
    /// Without one, nobody is told: whoever started the turn reads its end with [`result_of`].
    pub parent: Option<(&'a ThreadId, &'a RunId)>,
    /// A second start with the same id finds the turn of the first and starts none.
    pub request_id: &'a RequestId,
}

/// Text that is not the owner's nor an agent's.
#[derive(Clone, Copy)]
pub struct OutsideText<'a> {
    pub source: &'a OutsideSource,
    pub text: &'a str,
}

/// A turn that a message from outside starts in its own chat, with that chat's agent.
pub struct OutsideTurn<'a> {
    pub thread_id: &'a ThreadId,
    /// What the workflow asks of the agent, if it asks more than to answer the message.
    pub task: Option<&'a str>,
    /// The chat shows this.
    pub message: OutsideText<'a>,
    /// The id of the message, if it is in the chat already.
    pub posted_as: &'a str,
    /// The agent reads this: the message, and what the steps before said.
    pub prompt: &'a str,
    /// A second start with the same id finds the turn of the first and starts none.
    pub request_id: &'a RequestId,
}

/// What `delegate_task` does: checks who asks whom, then starts the teammate's turn.
pub fn delegate(turns: &Turns, task: DelegatedTask<'_>) -> Result<Started> {
    let storage = &turns.storage;
    if storage.is_outside_chat(task.space_id, task.thread_id)? {
        bail!("a chat with a message from outside cannot delegate");
    }
    let space = storage
        .get_space(task.space_id)?
        .context("space not found")?;
    check_targets(
        Path::new(&space.root_path),
        &space.id,
        task.caller,
        &[task.agent],
    )?;
    if storage.is_given_chat(&space.id, task.thread_id)? {
        bail!("a chat that was given a task cannot delegate");
    }
    let turn = TeammateTurn {
        agent: task.agent,
        task: task.task,
        outside: None,
        artifact: task.artifact,
        from_thread_id: task.thread_id,
        parent: Some((task.thread_id, task.run_id)),
        request_id: &format!("delegation:{}", Uuid::new_v4().simple()).into(),
    };
    // One more is refused, not queued: the agent that asked delegates it later. True for a chat
    // with no teammate of its own too: no result will come to wake it.
    start_teammate_turn(turns, &space.id, turn)?.with_context(|| {
        format!(
            "{MAX_ACTIVE_TEAMMATE_TURNS} teammates are working in this space. Delegate this later."
        )
    })
}

/// An agent gives tasks to the agents in its `delegates`, and to itself.
pub fn check_targets(
    root: &Path,
    space_id: &SpaceId,
    caller: &AgentId,
    targets: &[&AgentId],
) -> Result<()> {
    let agents = load_and_validate_space(root, space_id)?.agents;
    let caller_detail = agents.iter().find(|a| a.id == *caller);
    let delegates = caller_detail.map(|a| a.delegates.as_slice()).unwrap_or(&[]);
    for agent in targets {
        if !agents.iter().any(|a| a.id == **agent) {
            bail!("missing agent `{agent}`");
        }
        if *agent != caller && !delegates.contains(agent) {
            bail!("agent `{caller}` cannot delegate to `{agent}`");
        }
    }
    Ok(())
}

/// Calls `start` if the space has a place for one more turn that the owner did not ask for, and
/// no earlier call started a turn for this request. `None` when it has no place. A turn about
/// something from `outside` finds fewer places.
fn in_a_place(
    storage: &Storage,
    space_id: &SpaceId,
    request_id: &RequestId,
    outside: bool,
    start: impl FnOnce() -> Result<Option<Started>>,
) -> Result<Option<Started>> {
    // Two starts at once must not both take the last place, or both miss the other's turn.
    static STARTING: Mutex<()> = Mutex::new(());
    let _one_at_a_time = STARTING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(started) = storage.teammate_turn_of_request(space_id, request_id)? {
        return Ok(Some(started));
    }
    if storage.count_active_teammate_turns(space_id)? >= MAX_ACTIVE_TEAMMATE_TURNS {
        return Ok(None);
    }
    if outside && storage.count_active_outside_turns(space_id)? >= MAX_OUTSIDE_TURNS {
        return Ok(None);
    }
    start()
}

/// Starts a turn for a message from outside in its chat and returns as soon as the run is queued.
/// `None` when that chat is busy, or the space already runs as many such turns as it may:
/// nothing was started, and the end of a turn of the space is the time to ask again.
pub fn start_outside_turn(
    turns: &Turns,
    space_id: &SpaceId,
    turn: OutsideTurn<'_>,
) -> Result<Option<Started>> {
    let storage = &turns.storage;
    in_a_place(storage, space_id, turn.request_id, true, || {
        let message = NewMessage {
            role: MessageRole::Outside,
            from_thread_id: None,
            step_outcome: None,
            delegated_by: None,
            source: Some(turn.message.source),
            posted_as: Some(turn.posted_as),
            text: turn.message.text,
        };
        let queued = match storage.enqueue(
            space_id,
            TEAMMATE_CALLER,
            turn.request_id,
            turn.thread_id,
            message,
            &payload_hash(&turn.message.text),
        ) {
            Ok(queued) => queued,
            Err(StorageError::RunActive { .. }) => return Ok(None),
            Err(StorageError::ThreadNotFound) => bail!("{TURN_GONE}"),
            Err(err) => bail!("failed to queue the turn: {err:?}"),
        };
        let run_id = queued.ack.run_id.clone();
        let prompt = turn.prompt.to_string();
        turns.start_with_task(space_id, turn.thread_id, turn.task, prompt, queued);
        Ok(Some(Started {
            thread_id: turn.thread_id.clone(),
            run_id,
        }))
    })
}

/// Starts a teammate's turn in a new chat and returns as soon as the run is queued. `None` when
/// the space already runs as many teammates' turns as it may, and nothing was started.
pub fn start_teammate_turn(
    turns: &Turns,
    space_id: &SpaceId,
    turn: TeammateTurn<'_>,
) -> Result<Option<Started>> {
    let storage = &turns.storage;
    let outside = turn.outside.is_some();
    in_a_place(storage, space_id, turn.request_id, outside, || {
        let thread = storage.create_thread(space_id, turn.agent, &title_of(turn.task))?;
        let task = task_prompt(turn.task, turn.artifact);
        let text = match turn.outside {
            Some(outside) => format!("{task}\n{}", outside.text),
            None => task.clone(),
        };
        // The task comes from the chat that gave it, not from the owner.
        let message = NewMessage {
            role: MessageRole::Teammate,
            from_thread_id: Some(turn.from_thread_id),
            step_outcome: None,
            delegated_by: turn.parent,
            source: turn.outside.map(|outside| outside.source),
            posted_as: None,
            text: &text,
        };
        let queued = storage
            .enqueue(
                space_id,
                TEAMMATE_CALLER,
                turn.request_id,
                &thread.id,
                message,
                &payload_hash(&text),
            )
            .map_err(|e| anyhow::anyhow!("failed to queue the teammate's turn: {e:?}"))?;
        // The request already started a turn, and that turn is gone with its chat: there is no
        // result to wait for, and the chat just made would stay empty.
        if queued.replayed {
            let _ = storage.delete_thread(space_id, &thread.id);
            bail!("{TURN_GONE}");
        }
        let run_id = queued.ack.run_id.clone();
        match turn.outside {
            Some(outside) => {
                let outside = outside.text.to_string();
                turns.start_with_task(space_id, &thread.id, Some(&task), outside, queued);
            }
            None => turns.start(space_id, &thread.id, task, queued),
        }
        Ok(Some(Started {
            thread_id: thread.id,
            run_id,
        }))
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
pub fn title_of(task: &str) -> String {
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
/// the last thing the agent said in that run, or what happened when it said nothing. Over `max`
/// characters the reply loses its start.
pub fn result_of(
    storage: &Storage,
    space_id: &SpaceId,
    run_id: &RunId,
    max: usize,
) -> Result<(RunOutcome, String)> {
    let end = storage
        .get_run_end(space_id, run_id)?
        .with_context(|| format!("run {run_id} has not ended"))?;
    let error = end
        .error
        .map(|e| format!("Error ({}): {}", e.code, e.message));
    let text = result_text(error.as_deref(), end.reply.trim(), max, START_OMITTED);
    let text = match end.outcome {
        _ if !text.is_empty() => text,
        RunOutcome::Succeeded => "Finished without a reply.".to_string(),
        RunOutcome::Cancelled => "Stopped before it replied.".to_string(),
        _ => "Failed before it replied.".to_string(),
    };
    Ok((end.outcome, text))
}

/// The error first, then the reply. Over `max` characters the reply loses its start: an agent
/// concludes at the end. `start_omitted` stands there then, and says where the whole reply is.
pub fn result_text(error: Option<&str>, reply: &str, max: usize, start_omitted: &str) -> String {
    let error = error.map(|e| format!("{e}\n")).unwrap_or_default();
    let room = max.saturating_sub(error.chars().count());
    let count = reply.chars().count();
    if count <= room {
        return format!("{error}{reply}").trim().to_string();
    }
    let keep = room.saturating_sub(start_omitted.chars().count());
    let tail: String = reply.chars().skip(count - keep).collect();
    format!("{error}{start_omitted}{tail}")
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
    let (outcome, text) = result_of(storage, space_id, &owed.run_id, MAX_RESULT_CHARS)?;
    // The chat shows what the teammate said; the agent gets it inside a prompt that says what to do.
    let message = NewMessage {
        role: MessageRole::Teammate,
        from_thread_id: Some(&owed.thread_id),
        step_outcome: Some(outcome),
        delegated_by: None,
        source: None,
        posted_as: None,
        text: &text,
    };
    // One request per run: after a crash between the message and the mark, this sends no second one.
    let request_id = format!("delegation-result:{}", owed.run_id).into();
    let parent = &owed.parent_thread_id;
    let hash = payload_hash(&owed.run_id);
    match storage.enqueue(
        space_id,
        TEAMMATE_CALLER,
        &request_id,
        parent,
        message,
        &hash,
    ) {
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
        assert_eq!(result_text(None, "done", 100, START_OMITTED), "done");
        assert_eq!(
            result_text(Some("Error (x): y"), "", 100, START_OMITTED),
            "Error (x): y"
        );
        assert_eq!(
            result_text(Some("Error (x): y"), "part", 100, START_OMITTED),
            "Error (x): y\npart"
        );
    }

    #[test]
    fn a_long_result_keeps_its_error_and_its_end() {
        let reply = format!(
            "{}The conclusion. A question for the owner?",
            "ação ".repeat(100)
        );
        let text = result_text(Some("Error (x): y"), &reply, 120, START_OMITTED);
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
