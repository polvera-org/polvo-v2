//! What the `origin` of a run says: the chat that the run belongs to, and whether an event from
//! outside started it.

use anyhow::{Context, Result};

use crate::extensions::ReceivedEvent;
use crate::storage::Storage;
use crate::types::{SpaceId, ThreadId};

/// Stands before the chat in the `origin` of a run that an event started. The engine keeps
/// `origin` for us and only Polvo writes it, so no agent can make its run look like one.
const BY_EVENT: &str = "event:";

/// The `origin` of a run that an event started, which belongs to the chat `thread_id`.
pub(super) fn event_origin(thread_id: &ThreadId) -> String {
    format!("{BY_EVENT}{thread_id}")
}

/// Whether an event started a run. Its input is then the event.
pub(super) fn is_event_run(origin: Option<&str>) -> bool {
    origin.is_some_and(|origin| origin.starts_with(BY_EVENT))
}

/// The event that started a run, or `None` when a chat did.
pub(super) fn event_of(
    origin: Option<&str>,
    input: &serde_json::Value,
) -> Result<Option<ReceivedEvent>> {
    if !is_event_run(origin) {
        return Ok(None);
    }
    let event = serde_json::from_value(input.clone());
    event.context("the event of this run cannot be read")
}

/// The chat that a run belongs to and its space, or `None` when the chat is gone.
pub(super) fn origin_of(
    storage: &Storage,
    origin: Option<&str>,
) -> Result<Option<(SpaceId, ThreadId)>> {
    let Some(origin) = origin else {
        return Ok(None);
    };
    let thread_id = ThreadId::from(origin.strip_prefix(BY_EVENT).unwrap_or(origin));
    let space_id = storage.space_of_thread(&thread_id)?;
    Ok(space_id.map(|space_id| (space_id, thread_id)))
}
