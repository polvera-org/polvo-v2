use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use tokio::sync::broadcast::{Receiver, Sender, channel};

use crate::types::{API_VERSION, EventEnvelope, SpaceId, ThreadId};

/// How many events a stream may fall behind before it is closed.
const CHANNEL_CAPACITY: usize = 512;

/// Sends events to the open streams of a space. A stream that opens later does not get them.
#[derive(Clone, Default)]
pub struct EventHub {
    channels: Arc<Mutex<HashMap<SpaceId, Sender<EventEnvelope>>>>,
}

impl EventHub {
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

    /// Says that something in a space changed, without data. A client loads it again.
    pub fn publish_change(&self, space_id: &SpaceId, kind: &str) {
        self.publish(EventEnvelope {
            v: API_VERSION,
            space_id: space_id.clone(),
            cursor: 0,
            thread_id: ThreadId::default(),
            run_id: None,
            kind: kind.to_string(),
            data: serde_json::Value::Null,
        });
    }

    /// Ends every open stream. A server that stops waits for them.
    pub fn close(&self) {
        self.channels().clear();
    }

    fn channels(&self) -> MutexGuard<'_, HashMap<SpaceId, Sender<EventEnvelope>>> {
        self.channels.lock().expect("event hub mutex poisoned")
    }
}
