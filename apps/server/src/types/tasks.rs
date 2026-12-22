use crate::types::{AgentId, SpaceId, TaskId, TaskStatus, ThreadId};
use serde::{Deserialize, Serialize};

/// A task of the space, read from `tasks/<id>/<id>.md`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TaskSummary {
    pub id: TaskId,
    pub title: String,
    pub status: TaskStatus,
    /// What the file says, if that is no known status. The task then counts as `todo`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unknown_status: Option<String>,
    /// The priority in its status: the smallest number is first, and a task without one is last.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<f64>,
    /// Who should do it, as the file says: the id of an agent, `owner`, or a name nobody has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assignee: Option<String>,
    /// When the task or its comments last changed.
    pub updated_at: String,
    pub comments: usize,
    /// The chats whose agents changed its status, the latest first. A chat is missing if it is not
    /// certain that it was the one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chats: Vec<TaskChat>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TaskChat {
    pub thread_id: ThreadId,
    pub agent_id: AgentId,
    /// Missing once the chat is deleted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// When it last changed the status.
    pub at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TaskListResponse {
    pub v: u32,
    pub space_id: SpaceId,
    pub tasks: Vec<TaskSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TaskCommentRequest {
    pub text: String,
}
