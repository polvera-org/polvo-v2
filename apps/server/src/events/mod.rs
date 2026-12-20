use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{RwLock, broadcast};

use crate::types::{EventEnvelope, SpaceId};

const DEFAULT_CHANNEL_CAPACITY: usize = 512;

#[derive(Clone, Default)]
pub struct EventHub {
    channels: Arc<RwLock<HashMap<SpaceId, broadcast::Sender<EventEnvelope>>>>,
}

impl EventHub {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn subscribe(&self, space_id: &SpaceId) -> broadcast::Receiver<EventEnvelope> {
        let mut map = self.channels.write().await;
        let sender = map
            .entry(space_id.clone())
            .or_insert_with(|| broadcast::channel(DEFAULT_CHANNEL_CAPACITY).0);
        sender.subscribe()
    }

    pub async fn publish(&self, event: EventEnvelope) {
        let sender = {
            let map = self.channels.read().await;
            map.get(&event.space_id).cloned()
        };
        if let Some(tx) = sender {
            let _ = tx.send(event);
        }
    }

    pub async fn publish_many(&self, events: &[EventEnvelope]) {
        for event in events {
            self.publish(event.clone()).await;
        }
    }
}
