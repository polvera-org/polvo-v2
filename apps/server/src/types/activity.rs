use crate::types::{AgentId, NotedTaskStatus, RunId, RunOutcome, SpaceId, TaskId, ThreadId};
use serde::{Deserialize, Serialize};

/// What was done in a space since a moment, the oldest first.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActivityResponse {
    pub v: u32,
    pub space_id: SpaceId,
    /// When Polvo first looked at the tasks. The changes of that moment only say where the tasks stood.
    pub counting_since: Option<String>,
    /// Also the last change of each task that is in doing, however old.
    pub task_changes: Vec<TaskChange>,
    /// Every turn that was open at some time since then.
    pub turns: Vec<Turn>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TaskChange {
    pub task_id: TaskId,
    /// As it was then.
    pub title: String,
    pub status: NotedTaskStatus,
    /// `owner`, the id of an agent, or `agent` when it is not known which one.
    pub actor: String,
    /// The turn that made the change, when that is certain.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<ThreadId>,
    pub at: String,
}

/// One run of an agent.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Turn {
    pub run_id: RunId,
    pub agent_id: AgentId,
    pub thread_id: ThreadId,
    /// Missing while it waits, or if it ended before it could start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    /// For a turn that a restart of Polvo cut off, the last sign of it before that.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<RunOutcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    /// What its usage records add up to, in and out. Missing while it has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens: Option<u64>,
    /// Whether the account or the model had no room left.
    pub limit_reached: bool,
    /// Whether its end no longer waits for the owner: he dismissed it, or it was work for another
    /// chat, which has the result.
    pub handled: bool,
}
