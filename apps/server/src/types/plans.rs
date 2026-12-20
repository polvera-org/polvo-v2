use crate::types::{
    AgentId, AttemptId, AttemptState, NodeId, NodeState, PlanRunId, PlanState, RunId, SpaceId,
    ThreadId,
};
use serde::{Deserialize, Serialize};

/// Concurrent child-worker cap for the durable scheduler.
pub const MAX_CONCURRENT_PLAN_WORKERS: usize = 3;
/// Maximum attempts for one node, including the original claim.
pub const MAX_PLAN_ATTEMPTS: u32 = 3;
/// Nested execution is stored but rejected until a later checkpoint.
pub const MAX_PLAN_DISPATCH_DEPTH: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InlinePlanNode {
    pub id: NodeId,
    pub phase: String,
    pub agent: AgentId,
    pub title: String,
    #[serde(default)]
    pub depends_on: Vec<NodeId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DispatchPlanRequest {
    pub operation_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_thread_id: Option<ThreadId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_run_id: Option<RunId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispatcher_agent_id: Option<AgentId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nodes: Option<Vec<InlinePlanNode>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewPlanNode {
    pub node_id: NodeId,
    pub phase: String,
    pub agent_id: AgentId,
    pub title: String,
    pub detail: Option<String>,
    pub artifact: Option<String>,
    pub depends_on: Vec<NodeId>,
    pub state: NodeState,
    pub depth: u32,
    pub ancestry: Vec<AgentId>,
}

#[derive(Debug, Clone)]
pub struct NewPlanRun {
    pub space_id: SpaceId,
    pub operation_id: String,
    pub parent_thread_id: Option<ThreadId>,
    pub parent_run_id: Option<RunId>,
    pub dispatcher_agent_id: AgentId,
    pub root_agent_id: AgentId,
    pub parent_agent_id: Option<AgentId>,
    pub ancestry: Vec<AgentId>,
    pub depth: u32,
    pub source_path: Option<String>,
    pub source_revision: String,
    pub source_bytes: Vec<u8>,
    pub title: Option<String>,
    pub goal: Option<String>,
    pub nodes: Vec<NewPlanNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlanNodeSnapshot {
    pub node_id: NodeId,
    pub phase: String,
    pub agent_id: AgentId,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artifact: Option<String>,
    pub depends_on: Vec<NodeId>,
    pub state: NodeState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub child_thread_id: Option<ThreadId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub child_run_id: Option<RunId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attempt_id: Option<AttemptId>,
    pub depth: u32,
    pub ancestry: Vec<AgentId>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlanRunListResponse {
    pub v: u32,
    pub space_id: SpaceId,
    pub runs: Vec<PlanRunSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlanRunSnapshot {
    pub v: u32,
    pub plan_run_id: PlanRunId,
    pub space_id: SpaceId,
    pub operation_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_thread_id: Option<ThreadId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_run_id: Option<RunId>,
    pub dispatcher_agent_id: AgentId,
    pub root_agent_id: AgentId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_agent_id: Option<AgentId>,
    pub ancestry: Vec<AgentId>,
    pub depth: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
    pub source_revision: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goal: Option<String>,
    pub graph_revision: u32,
    pub status: PlanState,
    pub nodes: Vec<PlanNodeSnapshot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub revisions: Vec<PlanRevisionSnapshot>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlanRevisionSnapshot {
    pub graph_revision: u32,
    pub operation_id: String,
    pub reason: String,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct ClaimedPlanNode {
    pub plan_run_id: PlanRunId,
    pub node_id: NodeId,
    pub attempt_id: AttemptId,
    pub agent_id: AgentId,
    pub title: String,
    pub detail: Option<String>,
    pub artifact: Option<String>,
    pub depends_on: Vec<NodeId>,
    pub depth: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RetryPlanNodeRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graph_revision: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RevisePlanRequest {
    pub operation_id: String,
    pub graph_revision: u32,
    pub reason: String,
    pub nodes: Vec<InlinePlanNode>,
    #[serde(default)]
    pub cancelled_nodes: Vec<NodeId>,
}

#[derive(Debug, Clone)]
pub struct RevisePlanCommit {
    pub space_id: SpaceId,
    pub plan_run_id: PlanRunId,
    pub operation_id: String,
    pub expected_graph_revision: u32,
    pub reason: String,
    pub nodes: Vec<NewPlanNode>,
    pub cancelled_nodes: Vec<NodeId>,
}

#[derive(Debug, Clone)]
pub struct RevisePlanResult {
    pub snapshot: PlanRunSnapshot,
    pub child_run_ids: Vec<RunId>,
    pub replayed: bool,
}

#[derive(Debug, Clone)]
pub struct CancelPlanResult {
    pub snapshot: PlanRunSnapshot,
    pub child_run_ids: Vec<RunId>,
}

#[derive(Debug, Clone)]
pub struct PlanAttemptRecord {
    pub id: AttemptId,
    pub space_id: SpaceId,
    pub plan_run_id: PlanRunId,
    pub node_id: NodeId,
    pub attempt_number: u32,
    pub child_thread_id: Option<ThreadId>,
    pub child_run_id: Option<RunId>,
    pub state: AttemptState,
    pub result_summary: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewPlanNotification {
    pub space_id: SpaceId,
    pub plan_run_id: PlanRunId,
    pub attempt_id: AttemptId,
    pub parent_thread_id: Option<ThreadId>,
    pub parent_run_id: Option<RunId>,
    pub node_id: NodeId,
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlanNotificationRecord {
    pub id: String,
    pub plan_run_id: PlanRunId,
    pub attempt_id: AttemptId,
    pub node_id: NodeId,
    pub payload: serde_json::Value,
}

/// A parent notification that has not yet resumed Polvo.
#[derive(Debug, Clone)]
pub struct PendingPlanResume {
    pub id: String,
    pub space_id: SpaceId,
    pub plan_run_id: PlanRunId,
    pub attempt_id: AttemptId,
    pub parent_thread_id: Option<ThreadId>,
    pub node_id: NodeId,
    pub payload: serde_json::Value,
}

/// What a finished step tells the steps that depend on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PredecessorSummary {
    pub node_id: NodeId,
    pub title: String,
    pub summary: String,
}
