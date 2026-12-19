//! Durable plan-run persistence. No SQLite types belong here.

use anyhow::Result;

use crate::types::{
    CancelPlanResult, ClaimedPlanNode, EventEnvelope, NewPlanNotification, NewPlanRun,
    PendingPlanResume, PlanAttemptRecord, PlanNotificationRecord, PlanRunSnapshot,
    RevisePlanCommit, RevisePlanResult,
};

/// Outcome of an atomic live graph revision, including the durable update event.
#[derive(Debug, Clone)]
pub struct StoredReviseResult {
    pub result: RevisePlanResult,
    pub event: Option<EventEnvelope>,
}

/// Plan runs, once-only node claims, retries, cancel, and parent notifications.
pub trait PlanStore: Send + Sync {
    fn insert_plan_run(&self, run: &NewPlanRun) -> Result<PlanRunSnapshot>;

    fn get_plan_run(&self, space_id: &str, plan_run_id: &str) -> Result<Option<PlanRunSnapshot>>;

    fn find_plan_run_by_operation(
        &self,
        space_id: &str,
        operation_id: &str,
    ) -> Result<Option<PlanRunSnapshot>>;

    fn list_plan_runs(&self, space_id: &str) -> Result<Vec<PlanRunSnapshot>>;

    /// Claim ready nodes across every running graph in the space, fairly, up to `cap`.
    fn claim_ready_nodes(&self, space_id: &str, cap: usize) -> Result<Vec<ClaimedPlanNode>>;

    fn bind_attempt_launch(
        &self,
        attempt_id: &str,
        child_thread_id: &str,
        child_run_id: &str,
    ) -> Result<()>;

    fn find_attempt_by_child_run(
        &self,
        space_id: &str,
        child_run_id: &str,
    ) -> Result<Option<PlanAttemptRecord>>;

    fn find_attempt_by_child_thread(
        &self,
        space_id: &str,
        child_thread_id: &str,
    ) -> Result<Option<PlanAttemptRecord>>;

    fn finish_attempt(
        &self,
        attempt_id: &str,
        state: &str,
        summary: &str,
    ) -> Result<Option<PlanAttemptRecord>>;

    fn record_parent_notification(
        &self,
        note: &NewPlanNotification,
    ) -> Result<Option<EventEnvelope>>;

    fn list_plan_notifications(
        &self,
        space_id: &str,
        plan_run_id: &str,
    ) -> Result<Vec<PlanNotificationRecord>>;

    fn list_unresumed_plan_notifications(
        &self,
        space_id: Option<&str>,
        parent_thread_id: Option<&str>,
    ) -> Result<Vec<PendingPlanResume>>;

    fn mark_plan_notification_resumed(&self, notification_id: &str) -> Result<()>;

    fn mark_parentless_plan_notifications_resumed(&self) -> Result<usize>;

    fn list_attempts(&self, space_id: &str, plan_run_id: &str) -> Result<Vec<PlanAttemptRecord>>;

    fn predecessor_summaries(
        &self,
        plan_run_id: &str,
        depends_on: &[String],
    ) -> Result<Vec<(String, String, String)>>;

    fn cancel_plan_run(&self, space_id: &str, plan_run_id: &str) -> Result<CancelPlanResult>;

    fn retry_plan_node(
        &self,
        space_id: &str,
        plan_run_id: &str,
        node_id: &str,
        expected_graph_revision: Option<u32>,
    ) -> Result<PlanRunSnapshot>;

    fn find_plan_revision_by_operation(
        &self,
        space_id: &str,
        plan_run_id: &str,
        operation_id: &str,
    ) -> Result<Option<PlanRunSnapshot>>;

    fn revise_plan_run(&self, commit: &RevisePlanCommit) -> Result<StoredReviseResult>;

    fn reconcile_interrupted_plan_attempts(&self) -> Result<Vec<PlanAttemptRecord>>;
}
