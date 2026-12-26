use serde::{Deserialize, Serialize};

use crate::types::{AgentId, RunId, RunOutcome, RunState, SpaceId, ThreadId};

/// A teammate's turn that a chat started with `delegate_task`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Delegation {
    pub run_id: RunId,
    /// The teammate's chat.
    pub thread_id: ThreadId,
    pub agent_id: AgentId,
    /// The first line of the task.
    pub title: String,
    /// The turn that delegated.
    pub parent_run_id: RunId,
    pub created_at: String,
    pub status: RunState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<RunOutcome>,
}

/// Answer of `GET …/delegations?parent_thread_id=`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DelegationsResponse {
    pub v: u32,
    pub space_id: SpaceId,
    pub delegations: Vec<Delegation>,
}

/// The chat and the run of a teammate's turn that was just started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    pub thread_id: ThreadId,
    pub run_id: RunId,
}
