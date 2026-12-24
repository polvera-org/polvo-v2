use sandcrab_workflow::{RunId as WorkflowRunId, RunState as WorkflowRunState, StepId, StepState};
use serde::{Deserialize, Serialize};

use crate::types::{AgentId, RunId, SpaceId, ThreadId};

/// A run of a saved workflow that a chat started with `run_workflow`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkflowRunView {
    pub id: WorkflowRunId,
    /// The name of the workflow's file, without `.yaml`.
    pub name: String,
    pub state: WorkflowRunState,
    /// The turn of the chat that started the run. It places the card.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_run_id: Option<RunId>,
    /// A stop of the run has not returned yet. Until it has, no step is tried again.
    pub stopping: bool,
    pub created_at: String,
    pub steps: Vec<WorkflowStepView>,
}

/// A step of a run, in the order of the workflow.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkflowStepView {
    pub id: StepId,
    #[serde(rename = "type")]
    pub kind: String,
    pub depends_on: Vec<StepId>,
    pub state: StepState,
    /// Why a step skipped itself: what its action answered, or the condition that was false.
    /// A step that was skipped only because a step before it was has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skip_reason: Option<String>,
    /// Of an `agent_turn`: the teammate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<AgentId>,
    /// Of an `agent_turn`: the first line of its task. Of an `action`: `<extension>.<action>`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The chat of the step's latest turn, once it has started one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<ThreadId>,
}

/// Answer of `GET …/workflows/runs?origin_thread_id=`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkflowRunsResponse {
    pub v: u32,
    pub space_id: SpaceId,
    pub runs: Vec<WorkflowRunView>,
}

/// Answer of a stop or a retry: the run as it is now.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkflowRunResponse {
    pub v: u32,
    pub space_id: SpaceId,
    pub run: WorkflowRunView,
}
