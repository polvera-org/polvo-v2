use anyhow::Result;

use crate::plans::launch::schedule_ready_work;
use crate::storage::Storage;
use crate::turns::Turns;
use crate::types::{CancelPlanResult, NodeId, PlanRunId, PlanRunSnapshot, SpaceId};

pub async fn cancel_plan_run(
    turns: &Turns,
    space_id: &SpaceId,
    plan_run_id: &PlanRunId,
) -> Result<PlanRunSnapshot> {
    let CancelPlanResult { child_run_ids, .. } =
        turns.storage.cancel_plan_run(space_id, plan_run_id)?;
    for run_id in child_run_ids {
        turns.runtime.cancel(&run_id).await;
    }
    schedule_ready_work(turns, space_id)?;
    turns
        .storage
        .get_plan_run(space_id, plan_run_id)?
        .ok_or_else(|| anyhow::anyhow!("cancelled plan run missing"))
}

pub fn retry_plan_node(
    turns: &Turns,
    space_id: &SpaceId,
    plan_run_id: &PlanRunId,
    node_id: &NodeId,
    expected_graph_revision: Option<u32>,
) -> Result<PlanRunSnapshot> {
    turns
        .storage
        .retry_plan_node(space_id, plan_run_id, node_id, expected_graph_revision)?;
    schedule_ready_work(turns, space_id)?;
    turns
        .storage
        .get_plan_run(space_id, plan_run_id)?
        .ok_or_else(|| anyhow::anyhow!("retried plan run missing"))
}

pub fn reconcile_interrupted_plans(storage: &Storage) -> Result<usize> {
    let interrupted = storage.reconcile_interrupted_plan_attempts()?;
    Ok(interrupted.len())
}

pub fn schedule_spaces_after_restart(turns: &Turns) -> Result<()> {
    for space in turns.storage.list_spaces()? {
        schedule_ready_work(turns, &space.id)?;
    }
    Ok(())
}
