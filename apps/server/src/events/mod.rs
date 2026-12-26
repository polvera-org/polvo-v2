use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use tokio::sync::broadcast::{Receiver, Sender, channel};

use crate::types::{EventEnvelope, SpaceId};

/// How many events a stream may fall behind before it is closed.
const CHANNEL_CAPACITY: usize = 512;

/// Sends events to the open streams of a space. A stream that opens later does not get them.
#[derive(Clone, Default)]
pub struct EventStreams {
    channels: Arc<Mutex<HashMap<SpaceId, Sender<EventEnvelope>>>>,
}

impl EventStreams {
    pub fn subscribe(&self, space_id: &SpaceId) -> Receiver<EventEnvelope> {
        self.channels()
            .entry(space_id.clone())
            .or_insert_with(|| channel(CHANNEL_CAPACITY).0)
            .subscribe()
    }

    pub fn publish(&self, event: EventEnvelope) {
        if let Some(sender) = self.channels().get(&event.space_id) {
            let _ = sender.send(event);
        }
    }

    /// For a change that belongs to no space.
    pub fn publish_to_all(&self, kind: &str) {
        for (space_id, sender) in self.channels().iter() {
            let _ = sender.send(EventEnvelope::change(space_id, kind));
        }
    }

    /// Ends every open stream. A server that stops waits for them.
    pub fn close(&self) {
        self.channels().clear();
    }

    fn channels(&self) -> MutexGuard<'_, HashMap<SpaceId, Sender<EventEnvelope>>> {
        self.channels.lock().expect("event streams mutex poisoned")
    }
}
