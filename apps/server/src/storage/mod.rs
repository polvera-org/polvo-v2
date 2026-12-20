//! Polvo's operational database. Callers use [`Storage`]; its methods live in
//! `sqlite/`, one file per subject.

pub(crate) mod plan_rules;
mod secrets;
mod sqlite;

use sha2::{Digest, Sha256};

use crate::types::{AgentId, CancelAck, EventEnvelope, RevisePlanResult, RunId, SendAck};

pub use secrets::SecretStore;
pub use sqlite::Storage;

#[derive(Debug)]
pub enum StorageError {
    ThreadNotFound,
    RunNotFound,
    RequestConflict,
    RunActive { run_id: RunId },
    Other(anyhow::Error),
}

impl From<anyhow::Error> for StorageError {
    fn from(value: anyhow::Error) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug)]
pub struct EnqueueSendResult {
    pub ack: SendAck,
    pub events: Vec<EventEnvelope>,
    pub replayed: bool,
    pub project_dir: String,
    pub readonly_dir: String,
    pub agent_id: AgentId,
    pub native_session_id: Option<String>,
}

#[derive(Debug)]
pub struct CancelCommandResult {
    pub ack: CancelAck,
    pub replayed: bool,
}

#[derive(Debug)]
pub enum EventsReplay {
    Events(Vec<EventEnvelope>),
    Reset { reason: String, current_cursor: i64 },
}

/// Outcome of an atomic live graph revision, including the durable update event.
#[derive(Debug, Clone)]
pub struct StoredReviseResult {
    pub result: RevisePlanResult,
    pub event: Option<EventEnvelope>,
}

pub fn payload_hash(value: &impl serde::Serialize) -> String {
    let bytes = serde_json::to_vec(value).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    hex::encode(hasher.finalize())
}
