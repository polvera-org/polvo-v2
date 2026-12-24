//! The runs that events of extensions start.

use anyhow::{Context, Result, bail};
use sandcrab_workflow::{RunFilter, RunId};

use super::{ApprovedWorkflow, event_origin, start_run};
use crate::delegation::title_of;
use crate::extensions::ReceivedEvent;
use crate::storage::OutsideMessage;
use crate::turns::Turns;
use crate::types::{OutsideSource, one_line};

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
