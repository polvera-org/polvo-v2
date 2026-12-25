//! What waits in a chat, offered to the turn that runs there.

use tracing::error;

use super::Turns;
use crate::runtime::Steered;
use crate::types::{RunId, SpaceId, ThreadId};

impl Turns {
    /// Offers all that waits in a chat to its running turn, as one message. Once the agent has it,
    /// it is a message of the turn; else it goes on waiting for the end of the turn.
    pub(super) async fn offer_queue(self, space_id: SpaceId, thread_id: ThreadId, run_id: RunId) {
        // Else each batch of tools would lock the messages for a moment, for nothing.
        if !self.runtime.can_steer(&run_id) {
            return;
        }
        let text = match self.storage.offer_queue(&space_id, &thread_id, &run_id) {
            Ok(Some(text)) => text,
            Ok(None) => return,
            Err(err) => return error!(error = %err, %run_id, "failed to offer the queued messages"),
        };
        if self.runtime.steer(&run_id, &text).await == Steered::Taken {
            let saved = (self.storage).record_steered(&space_id, &thread_id, &run_id, &text);
            match saved {
                Ok(()) => return,
                Err(err) => {
                    error!(error = %err, %run_id, "failed to save a message that the agent took")
                }
            }
        }
        self.end_offer(&space_id, &thread_id, &run_id);
    }

    /// The turn did not take what it was offered: the owner can edit and remove it again.
    pub(super) fn end_offer(&self, space_id: &SpaceId, thread_id: &ThreadId, run_id: &RunId) {
        if let Err(err) = self.storage.end_offer(space_id, thread_id, run_id) {
            error!(error = %err, %run_id, "failed to end the offer of the queued messages");
        }
    }
}
