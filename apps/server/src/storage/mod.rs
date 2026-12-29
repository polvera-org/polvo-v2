//! Polvo's operational database. Callers use [`Storage`]; its methods live in
//! `sqlite/`, one file per subject.

mod secrets;
mod sqlite;

use sha2::{Digest, Sha256};

use crate::types::{
    AgentId, CancelAck, EventEnvelope, ExtensionId, MessageRole, OutsideSource, QueuedAck,
    ReceivedEventId, RunId, RunOutcome, SendAck, SpaceId, TaskId, ThreadId,
};

pub use secrets::SecretStore;
pub use sqlite::{
    AgentBusy, AgentInUse, DATABASE_FILE, Messages, OwedResult, RunEnd, Storage, TEAMMATE_CALLER,
    outside_message_id,
};

#[derive(Debug)]
pub enum StorageError {
    ThreadNotFound,
    RunNotFound,
    RequestConflict,
    RunActive {
        run_id: RunId,
    },
    WorkflowActive,
    MainChat,
    /// It does not wait any more: it was sent or removed.
    QueuedMessageNotFound,
    /// The running turn is asked to take it.
    QueuedMessageOffered,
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
    /// How the teammate's turn ended, when the message brings its result.
    pub step_outcome: Option<RunOutcome>,
    /// The chat and the turn that gave this run to a teammate. Its result goes back to that chat.
    pub delegated_by: Option<(&'a ThreadId, &'a RunId)>,
    /// Where an `outside` message came from, or the text from outside that a task is about.
    pub source: Option<&'a OutsideSource>,
    /// The id under which an `outside` message is in its chat already. The first run for it takes
    /// it over; a later one, such as a second try, adds the message again.
    pub posted_as: Option<&'a str>,
    pub text: &'a str,
}

/// What an event brings to the chat of its conversation.
#[derive(Debug, Clone, Copy)]
pub struct OutsideMessage<'a> {
    pub source: &'a OutsideSource,
    /// The service's key of the conversation.
    pub conversation: &'a str,
    pub event_id: &'a str,
    /// Of the chat, if this is its first message.
    pub title: &'a str,
    pub text: &'a str,
}

/// A webhook request that `receive` has not read yet.
#[derive(Debug)]
pub struct SavedRequest {
    pub id: ReceivedEventId,
    pub space_id: SpaceId,
    pub extension_id: ExtensionId,
    pub headers_json: String,
    pub body: String,
}

/// A task that has just moved to done, in a change that may start work.
#[derive(Debug)]
pub struct DoneTask {
    /// The row of the change.
    pub change_id: i64,
    pub task_id: TaskId,
    pub title: String,
    /// See `TaskChange::actor`.
    pub actor: String,
}

/// An event whose workflows have to run.
#[derive(Debug)]
pub struct AcceptedEvent {
    pub id: ReceivedEventId,
    pub space_id: SpaceId,
    /// What `receive` made of the request.
    pub event_json: String,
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
    /// Where the message came from, when it is from outside Polvo or holds such a text.
    pub source: Option<OutsideSource>,
}

/// What became of a message of the owner.
#[derive(Debug)]
pub enum Sent {
    /// The chat was free: the message started a run.
    Started(EnqueueSendResult),
    /// The chat was busy: the message waits.
    Queued(QueuedAck),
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
