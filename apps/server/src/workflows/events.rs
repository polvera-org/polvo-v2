//! The runs that events of extensions start, and the one worker that starts them.
//!
//! A webhook saves a request in `received_events` and wakes [`dispatch_events`]. It lets
//! `receive` read the requests of each connection in the order they came, drops what may not start
//! work, and starts the workflows that the owner turned on for the others. An event of Polvo itself
//! comes through [`raise_event`] and goes the same way from there. A conversation has one run at a
//! time: all workflows of its first event, one after the other, then those of the next event. All
//! that it knows is in the database, so after a restart it goes on where it was.

use std::collections::HashSet;
use std::time::Duration;

use anyhow::{Context, Error, Result, anyhow, bail};
use chrono::{TimeDelta, Utc};
use futures_util::StreamExt;
use futures_util::stream::FuturesUnordered;
use sandcrab_workflow::{RunFilter, RunId, RunRecord};
use tokio::time::{Instant, interval_at};
use tracing::error;

use super::{ApprovedWorkflow, approved_workflow, event_of, event_origin, origin_of, start_run};
use crate::delegation::{MAX_OUTSIDE_TURNS, title_of};
use crate::extensions::{MAX_EVENT_BYTES, ReceiveError, ReceiveInput, ReceivedEvent, run_receive};
use crate::storage::{AcceptedEvent, OutsideMessage, SavedRequest, Storage};
use crate::turns::Turns;
use crate::types::{ExtensionId, OutsideSource, POLVO_EXTENSION, SenderId, SpaceId, one_line};

/// How many runs the events of an extension start in a space within an hour. Those above it are
/// dropped and not kept for later, or two bots that answer each other would go on for ever. Each
/// event of Polvo's own extension has so many to itself: no outsider sends them, and many tasks
/// done at once must not make a schedule miss its run.
pub const MAX_EVENT_RUNS_PER_HOUR: usize = 60;
const HOUR: TimeDelta = TimeDelta::hours(1);
/// How long a done event is known, so that a retry of the service is dropped. Slack tries again
/// for a day at most.
const KNOWN_FOR: TimeDelta = TimeDelta::days(2);
/// What nobody tells the worker, such as a workflow's file that is again what the owner approved,
/// or a sandbox that can start again, it finds after this time.
const LOOK_AGAIN: Duration = Duration::from_secs(60);

/// Takes an event that Polvo raises itself, and starts its workflows as those of any other event:
/// what the owner approved, one run at a time in a conversation, and the limit per hour. There is
/// no request to check and nothing for `receive` to read, so it is saved as one that may start
/// work. Its `from` says who caused it. The connection of Polvo's extension is open to everyone,
/// so the one rule for who may start work lets it through.
///
/// False when an event with this `id` was raised in the last days, or the space is gone. An event
/// that could never start work is an error, and nothing is saved: the worker would try it for ever.
pub fn raise_event(turns: &Turns, space_id: &SpaceId, event: &ReceivedEvent) -> Result<bool> {
    let event = event_to_save(event)?;
    let raised = save_events(&turns.storage, space_id, &[event])?;
    if raised {
        turns.events_due.notify_one();
    }
    Ok(raised)
}

/// The id and the JSON of an event of Polvo, or why it could never start work.
pub(super) fn event_to_save(event: &ReceivedEvent) -> Result<(String, String)> {
    if !event.event.extension.is_polvo() {
        bail!("{} is not an event of Polvo", event.event);
    }
    if event.restricted {
        bail!("{} has no allowlist to be restricted to", event.event);
    }
    let event = event.clone().bounded();
    let event = event.map_err(|why| anyhow!("an event of Polvo has {why}"))?;
    let json = serde_json::to_string(&event)?;
    if json.len() > MAX_EVENT_BYTES {
        bail!("{} is larger than 64 KiB", event.event);
    }
    Ok((event.id, json))
}

/// Saves what [`event_to_save`] made, all or none, and does not wake the worker: there is none yet
/// at the start of the server. Returns whether one is new.
pub(super) fn save_events(
    storage: &Storage,
    space_id: &SpaceId,
    events: &[(String, String)],
) -> Result<bool> {
    let polvo: ExtensionId = POLVO_EXTENSION.parse().map_err(Error::msg)?;
    let raised = storage.save_accepted_events(space_id, &polvo, events)? > 0;
    if raised {
        storage.note_event(space_id, &polvo)?;
    }
    Ok(raised)
}

/// Works on the saved events for as long as the server runs. Start it once, after `resume`. It must
/// be the only one on a data folder: nothing stops two workers from starting the same run twice.
pub async fn dispatch_events(turns: Turns) {
    loop {
        if let Err(err) = dispatch(&turns).await {
            error!(error = %format!("{err:#}"), "failed to work on the received events");
        }
        let _ = tokio::time::timeout(LOOK_AGAIN, turns.events_due.notified()).await;
    }
}

/// Does all that can be done now.
async fn dispatch(turns: &Turns) -> Result<()> {
    let storage = &turns.storage;
    storage.delete_done_events(Utc::now() - KNOWN_FOR)?;
    // One request of a connection at a time, so its events keep their order and a repeat finds the
    // first. A connection whose `receive` could not run stays here too, until the next wake-up.
    let mut held = HashSet::new();
    let mut could_not_run = Vec::new();
    let mut reading = FuturesUnordered::new();
    let mut look_again = interval_at(Instant::now() + LOOK_AGAIN, LOOK_AGAIN);
    loop {
        start_next_runs(turns)?;
        for request in storage.first_unread_requests()? {
            let connection = (request.space_id.clone(), request.extension_id.clone());
            if held.insert(connection.clone()) {
                reading.push(async move { (connection, read(turns, request).await) });
            }
        }
        if reading.is_empty() {
            return Ok(());
        }
        tokio::select! {
            Some((connection, read)) = reading.next() => {
                if read? {
                    held.remove(&connection);
                } else {
                    could_not_run.push(connection);
                }
            }
            // Another connection need not wait for a slow `receive`.
            () = turns.events_due.notified() => {
                for connection in could_not_run.drain(..) {
                    held.remove(&connection);
                }
            }
            // The other connections may have work without an end, and nothing that wakes the worker.
            _ = look_again.tick() => turns.events_due.notify_one(),
        }
    }
}

/// Lets `receive` read a request, and decides whether its event may start work. False when
/// `receive` could not run: the request stays as it is.
async fn read(turns: &Turns, request: SavedRequest) -> Result<bool> {
    let storage = &turns.storage;
    let (space_id, extension_id) = (&request.space_id, &request.extension_id);
    let input = ReceiveInput {
        headers: serde_json::from_str(&request.headers_json)?,
        body: request.body,
    };
    let read = run_receive(turns.data_dir(), extension_id, &input).await;
    if let Err(ReceiveError::NotRun(why)) = &read {
        storage.note_waiting(request.id, Some(why))?;
        return Ok(false);
    }
    storage.note_waiting(request.id, None)?;
    let event = match read {
        Ok(Some(event)) => event,
        Ok(None) => {
            storage.finish_event(request.id)?;
            return Ok(true);
        }
        Err(err) => {
            storage.note_event_error(space_id, extension_id, &err.to_string())?;
            storage.note_event(space_id, extension_id)?;
            storage.finish_event(request.id)?;
            return Ok(true);
        }
    };
    if !storage.claim_event(request.id, &event.id)? {
        storage.finish_event(request.id)?;
        return Ok(true);
    }
    storage.note_event(space_id, extension_id)?;
    if may_start_work(storage, space_id, &event)? {
        storage.accept_event(request.id, &serde_json::to_string(&event)?)?;
    } else {
        storage.finish_event(request.id)?;
    }
    Ok(true)
}

/// Whether the sender of an event may start work now. One who may not is noted as refused. Asked
/// when the event is read, and again when a run starts: the event may have waited for days.
fn may_start_work(storage: &Storage, space_id: &SpaceId, event: &ReceivedEvent) -> Result<bool> {
    let sender: SenderId = event.from.parse().map_err(Error::msg)?;
    let extension_id = &event.event.extension;
    let may = storage.may_start_work(space_id, extension_id, &sender, event.restricted)?;
    if !may {
        storage.note_refused_sender(space_id, &event.event, &sender, &event.text)?;
    }
    Ok(may)
}

/// Starts the next run of every conversation that has none now, as far as each space has room.
fn start_next_runs(turns: &Turns) -> Result<()> {
    let engine = turns.workflows();
    let engine = engine.context("this server runs no workflows")?;
    loop {
        let unfinished = RunFilter {
            unfinished: true,
            ..RunFilter::default()
        };
        let mut running = engine.runs(&unfinished)?;
        let mut went_on = false;
        for saved in turns.storage.first_events_of_conversations()? {
            let event: ReceivedEvent = serde_json::from_str(&saved.event_json)?;
            if has_to_wait(turns, &running, &saved.space_id, &event)? {
                continue;
            }
            match start_next_run(turns, &saved, &event) {
                Ok(did) => {
                    turns.storage.note_waiting(saved.id, None)?;
                    if did {
                        went_on = true;
                        running = engine.runs(&unfinished)?;
                    }
                }
                // The event waits: the next look tries again.
                Err(err) => {
                    let error = format!("{} could not start its workflow: {err:#}", event.event);
                    turns.storage.note_waiting(saved.id, Some(&error))?;
                }
            }
        }
        // The next event of a conversation may be the first one now, and a run may have ended.
        if !went_on {
            return Ok(());
        }
    }
}

/// Whether an event has to wait for the end of a run: one of its conversation, or any of its space
/// when events have all the runs there that they may have at once. No more can run than have a
/// place for a turn, and what waits here is still checked before it starts. A run that the owner
/// tries again counts too.
fn has_to_wait(
    turns: &Turns,
    running: &[RunRecord],
    space_id: &SpaceId,
    event: &ReceivedEvent,
) -> Result<bool> {
    let mut of_space = 0;
    for run in running {
        let origin = run.origin.as_deref();
        let Some(other) = event_of(origin, &run.input).ok().flatten() else {
            continue;
        };
        // A run whose chat was deleted is in nobody's way.
        if !origin_of(&turns.storage, origin)?.is_some_and(|(space, _)| space == *space_id) {
            continue;
        }
        of_space += 1;
        let is_same_conversation = other.event.extension == event.event.extension
            && other.conversation == event.conversation;
        if is_same_conversation || of_space >= MAX_OUTSIDE_TURNS {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Starts the next workflow of an event, or ends the event: none is left, its sender may not start
/// work any more, or the limit per hour is reached. Returns false when it did neither. An event
/// waits while a workflow is not what the owner approved, or cannot run: the settings show which
/// and why.
fn start_next_run(turns: &Turns, saved: &AcceptedEvent, event: &ReceivedEvent) -> Result<bool> {
    let storage = &turns.storage;
    let (space_id, extension_id) = (&saved.space_id, &event.event.extension);
    let Some(rules) = storage.event_rules(space_id, extension_id)? else {
        // The connection was removed just now, and the event with it.
        return Ok(false);
    };
    let started = storage.workflows_started_for(saved.id)?;
    let next = rules.subscriptions.iter().find(|subscription| {
        subscription.event == event.event
            && !started
                .iter()
                .any(|name| name == subscription.workflow.as_str())
    });
    let Some(subscription) = next else {
        storage.finish_event(saved.id)?;
        return Ok(true);
    };
    let space = storage.get_space(space_id)?.context("space not found")?;
    let root = space.root_path.as_ref();
    let Ok(approved) = approved_workflow(turns, space_id, root, subscription) else {
        return Ok(false);
    };
    if !may_start_work(storage, space_id, event)? {
        storage.finish_event(saved.id)?;
        return Ok(true);
    }
    let since = Utc::now() - HOUR;
    let limit = MAX_EVENT_RUNS_PER_HOUR;
    let of_event = extension_id.is_polvo().then_some(&event.event);
    let full = storage.start_of_event_run(space_id, extension_id, of_event, limit, since)?;
    if let Some(at) = full {
        storage.pause_events(space_id, extension_id, at + HOUR)?;
        let error = format!(
            "{limit} runs started within an hour, so {} did not start {}",
            event.event, subscription.workflow
        );
        storage.note_event_error(space_id, extension_id, &error)?;
        storage.finish_event(saved.id)?;
        return Ok(true);
    }
    start_from_event(turns, approved, event)?;
    storage.note_event_run(saved.id, &subscription.workflow)?;
    // Only what was there before the start: the run may have failed at once. The error of an
    // earlier workflow of this event stays too.
    if let (true, Some(old)) = (started.is_empty(), &rules.last_error) {
        storage.clear_event_error(space_id, extension_id, old)?;
    }
    Ok(true)
}

/// Starts a run for an event. The caller has checked that the sender may start work; no agent
/// asked for it, so nobody's `delegates` matter. The run belongs to the chat that the approved
/// agent has for the conversation, which holds the message before the run starts. Its end starts
/// no turn, and a run that failed leaves the chat free for the next event.
///
/// A second call for the same event and workflow finds the run of the first: a server that
/// stopped just after a start can ask again.
pub fn start_from_event(
    turns: &Turns,
    approved: ApprovedWorkflow,
    event: &ReceivedEvent,
) -> Result<RunId> {
    if event.event != approved.event {
        bail!(
            "this workflow is on for {}, not for {}",
            approved.event,
            event.event
        );
    }
    let engine = turns.workflows();
    let engine = engine.context("this server runs no workflows")?;
    let service = &event.event.extension;
    let message = OutsideMessage {
        source: &OutsideSource {
            service: service.clone(),
            sender: event.from.clone(),
        },
        conversation: &event.conversation,
        event_id: &event.id,
        // With the service before it, no stranger can give a chat the name of the main one.
        title: &title_of(&format!("{service}: {}", one_line(&event.text))),
        text: &event.text,
    };
    let chat =
        (turns.storage).post_outside_message(&approved.space_id, &approved.agent_id, message)?;
    let origin = event_origin(&chat);
    let of_chat = RunFilter {
        origin: Some(origin.clone()),
        ..RunFilter::default()
    };
    let started = engine.runs(&of_chat)?.into_iter().find(|run| {
        run.workflow.name == approved.workflow.name && run.input["id"] == event.id.as_str()
    });
    match started {
        Some(run) => Ok(run.id),
        None => start_run(
            &engine,
            approved.workflow,
            serde_json::to_value(event)?,
            origin,
        ),
    }
}
