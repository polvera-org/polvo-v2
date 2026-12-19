//! Durable plan-run persistence. No SQLite types belong here.

use anyhow::Result;

use crate::types::{
    ClaimedPlanNode, EventEnvelope, NewPlanNotification, NewPlanRun, PlanAttemptRecord,
    PlanNotificationRecord, PlanRunSnapshot,
};

/// Plan runs, once-only node claims, and parent completion notifications.
pub trait PlanStore: Send + Sync {
    fn insert_plan_run(&self, run: &NewPlanRun) -> Result<PlanRunSnapshot>;

    fn get_plan_run(&self, space_id: &str, plan_run_id: &str) -> Result<Option<PlanRunSnapshot>>;

    fn find_plan_run_by_operation(
        &self,
        space_id: &str,
        operation_id: &str,
    ) -> Result<Option<PlanRunSnapshot>>;

    fn list_plan_runs(&self, space_id: &str) -> Result<Vec<PlanRunSnapshot>>;

    fn claim_ready_nodes(
        &self,
        space_id: &str,
        plan_run_id: &str,
        cap: usize,
    ) -> Result<Vec<ClaimedPlanNode>>;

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

    fn predecessor_summaries(
        &self,
        plan_run_id: &str,
        depends_on: &[String],
    ) -> Result<Vec<(String, String, String)>>;
}
