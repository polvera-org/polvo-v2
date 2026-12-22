//! Polvo's operational database. Callers use [`Storage`]; its methods live in
//! `sqlite/`, one file per subject.

pub(crate) mod plan_rules;
mod secrets;
mod sqlite;

use sha2::{Digest, Sha256};

use crate::types::{
    AgentId, AttemptState, CancelAck, EventEnvelope, MessageRole, RunId, SendAck, ThreadId,
};

pub use secrets::SecretStore;
pub use sqlite::Storage;

#[derive(Debug)]
pub enum StorageError {
    ThreadNotFound,
    RunNotFound,
    RequestConflict,
    RunActive { run_id: RunId },
    MainChat,
    Other(anyhow::Error),
}

impl From<anyhow::Error> for StorageError {
    fn from(value: anyhow::Error) -> Self {
        Self::Other(value)
    }
}

/// A message that starts a run of a chat.
#[derive(Debug, Clone, Copy)]
pub struct NewMessage<'a> {
    pub role: MessageRole,
    /// The chat that a `teammate` message came from.
    pub from_thread_id: Option<&'a ThreadId>,
    /// How the step ended, when the message brings its result.
    pub step_outcome: Option<AttemptState>,
    pub text: &'a str,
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

pub fn payload_hash(value: &impl serde::Serialize) -> String {
    let bytes = serde_json::to_vec(value).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    hex::encode(hasher.finalize())
}
