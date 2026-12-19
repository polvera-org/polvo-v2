use std::sync::Arc;

use anyhow::Result;

use crate::events::EventHub;
use crate::plans::launch::schedule_ready_work;
use crate::runtime::Runtime;
use crate::storage::Storage;
use crate::types::{CancelPlanResult, PlanRunSnapshot};

pub async fn cancel_plan_run(
    storage: &Storage,
    hub: &EventHub,
    runtime: Arc<dyn Runtime>,
    space_id: &str,
    plan_run_id: &str,
) -> Result<PlanRunSnapshot> {
    let CancelPlanResult { child_run_ids, .. } =
        storage.store().cancel_plan_run(space_id, plan_run_id)?;
    for run_id in child_run_ids {
        runtime.cancel(&run_id).await;
    }
    schedule_ready_work(storage, hub, runtime, space_id)?;
    storage
        .store()
        .get_plan_run(space_id, plan_run_id)?
        .ok_or_else(|| anyhow::anyhow!("cancelled plan run missing"))
}

pub fn retry_plan_node(
    storage: &Storage,
    hub: &EventHub,
    runtime: Arc<dyn Runtime>,
    space_id: &str,
    plan_run_id: &str,
    node_id: &str,
    expected_graph_revision: Option<u32>,
) -> Result<PlanRunSnapshot> {
    storage
        .store()
        .retry_plan_node(space_id, plan_run_id, node_id, expected_graph_revision)?;
    schedule_ready_work(storage, hub, runtime, space_id)?;
    storage
        .store()
        .get_plan_run(space_id, plan_run_id)?
        .ok_or_else(|| anyhow::anyhow!("retried plan run missing"))
}

pub fn reconcile_interrupted_plans(storage: &Storage) -> Result<usize> {
    let interrupted = storage.store().reconcile_interrupted_plan_attempts()?;
    Ok(interrupted.len())
}

pub fn schedule_spaces_after_restart(
    storage: &Storage,
    hub: &EventHub,
    runtime: Arc<dyn Runtime>,
) -> Result<()> {
    for space in storage.list_spaces()? {
        schedule_ready_work(storage, hub, runtime.clone(), &space.id)?;
    }
    Ok(())
}
