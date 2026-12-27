//! What the owner sends to a busy chat waits on the server (`queued_messages`) and goes to the
//! agent as one message when the chat is free: at the end of a turn, at a start of the server, or
//! at once when the owner asks.

use tracing::error;

use crate::storage::StorageError;
use crate::turns::Turns;
use crate::types::{RunId, SpaceId, ThreadId};

/// Sends what waits in every free chat of a space. A start of the server calls this, for a turn
/// that ended just before a stop.
pub fn deliver(turns: &Turns, space_id: &SpaceId) {
    let threads = turns.storage.threads_with_queue(space_id);
    let threads = threads.unwrap_or_else(|err| {
        error!(error = %err, %space_id, "failed to list the chats with queued messages");
        Vec::new()
    });
    for thread_id in &threads {
        deliver_to(turns, space_id, thread_id);
    }
}

/// Sends what waits in a chat, as one message that starts one turn. After a turn that was stopped
/// or failed it waits until the owner writes again in the chat or asks to send it now. Returns the
/// turn that keeps the chat busy, if one does: its end calls this again.
pub fn deliver_to(turns: &Turns, space_id: &SpaceId, thread_id: &ThreadId) -> Option<RunId> {
    let asked = || turns.send_now.lock().unwrap_or_else(|e| e.into_inner());
    let now = asked().contains(thread_id);
    let sent = turns.storage.send_queue(space_id, thread_id, now);
    if let Err(StorageError::RunActive { run_id }) = sent {
        return Some(run_id);
    }
    // Only the call that saw the mark takes it away: a late end of an older turn would take the
    // mark of a newer one.
    if now {
        asked().remove(thread_id);
    }
    match sent {
        Ok(Some((text, queued))) => turns.start(space_id, thread_id, text, queued),
        Ok(None) => {}
        Err(err) => error!(error = ?err, %thread_id, "failed to send the queued messages"),
    }
    None
}

/// The owner asked to send what waits in a chat now: the agent is stopped if it works, and the
/// end of its turn sends it, before anything else can take the chat.
pub async fn send_now(turns: &Turns, space_id: &SpaceId, thread_id: &ThreadId) {
    turns
        .send_now
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(thread_id.clone());
    if let Some(run_id) = deliver_to(turns, space_id, thread_id) {
        turns.runtime.cancel(&run_id).await;
    }
}
