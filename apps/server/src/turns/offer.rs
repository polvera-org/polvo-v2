//! What waits in a chat, offered to the turn that runs there.

use anyhow::Result;
use tracing::error;

use super::Turns;
use crate::runtime::Steered;
use crate::types::{QueuedMessage, QueuedMessageId, RunId, SpaceId, ThreadId};

impl Turns {
    /// Takes a waiting message out. `None` when it does not wait any more: it was sent, removed, or
    /// offered to the running turn.
    pub fn remove_queued(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        id: &QueuedMessageId,
    ) -> Result<Option<QueuedMessage>> {
        let offered = self.offered.lock().unwrap_or_else(|e| e.into_inner());
        if offered.contains(id) {
            return Ok(None);
        }
        self.storage.remove_queued(space_id, thread_id, id)
    }

    /// Offers all that waits in a chat to its running turn, as one message. Once the agent has it,
    /// it is a message of the turn; else it goes on waiting for the end of the turn.
    pub(super) async fn offer_queue(self, space_id: SpaceId, thread_id: ThreadId, run_id: RunId) {
        let offer = match Offer::of_all_that_waits(&self, &space_id, &thread_id, &run_id) {
            Ok(offer) => offer,
            Err(err) => return error!(error = %err, %run_id, "failed to read the queued messages"),
        };
        if offer.text.is_empty() || self.runtime.steer(&run_id, &offer.text).await != Steered::Taken
        {
            return;
        }
        let saved =
            (self.storage).record_steered(&space_id, &thread_id, &run_id, &offer.ids, &offer.text);
        if let Err(err) = saved {
            error!(error = %err, %run_id, "failed to save a message that the agent took");
        }
    }
}

/// Queued messages that nobody can take out while a turn is asked to take them.
struct Offer<'a> {
    turns: &'a Turns,
    ids: Vec<QueuedMessageId>,
    text: String,
}

impl<'a> Offer<'a> {
    fn of_all_that_waits(
        turns: &'a Turns,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        run_id: &RunId,
    ) -> Result<Self> {
        // Held over the read, so that none is taken out in between.
        let mut offered = turns.offered.lock().unwrap_or_else(|e| e.into_inner());
        let (ids, text) = (turns.storage).queue_for_run(space_id, thread_id, run_id)?;
        offered.extend(ids.iter().cloned());
        Ok(Self { turns, ids, text })
    }
}

impl Drop for Offer<'_> {
    fn drop(&mut self) {
        let mut offered = self.turns.offered.lock().unwrap_or_else(|e| e.into_inner());
        self.ids.iter().for_each(|id| {
            offered.remove(id);
        });
    }
}
