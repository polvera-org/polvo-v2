use std::path::Path;
use std::sync::Arc;

use anyhow::{Result, bail};

use crate::events::EventHub;
use crate::plans::launch::schedule_ready_work;
use crate::plans::validate::{authorize_dispatch, validate_dispatch_targets};
use crate::plans::{MAX_STEPS, MIN_STEPS, PlanPhase, PlanStep, is_stable_id};
use crate::runtime::Runtime;
use crate::storage::Storage;
use crate::types::{
    InlinePlanNode, NewPlanNode, PlanRunSnapshot, RevisePlanCommit, RevisePlanRequest,
};

#[allow(clippy::too_many_arguments)]
pub fn revise_plan(
    storage: &Storage,
    hub: &EventHub,
    runtime: Arc<dyn Runtime>,
    space_id: &str,
    space_root: &Path,
    caller_agent_id: &str,
    plan_run_id: &str,
    req: &RevisePlanRequest,
) -> Result<PlanRunSnapshot> {
    let operation_id = req.operation_id.trim();
    if operation_id.is_empty() {
        bail!("operation_id is required");
    }
    if req.reason.trim().is_empty() {
        bail!("reason is required");
    }
    if let Some(existing) =
        storage
            .store()
            .find_plan_revision_by_operation(space_id, plan_run_id, operation_id)?
    {
        return Ok(existing);
    }

    let current = storage
        .store()
        .get_plan_run(space_id, plan_run_id)?
        .ok_or_else(|| anyhow::anyhow!("plan run not found"))?;
    if current.status == "cancelled" {
        bail!("cancelled plan runs cannot be revised");
    }
    if req.graph_revision != current.graph_revision {
        bail!("stale graph revision");
    }

    authorize_dispatch(
        storage.store(),
        space_root,
        space_id,
        caller_agent_id,
        current.parent_thread_id.as_deref(),
    )?;
    let steps = steps_from_inline(&req.nodes)?;
    validate_dispatch_targets(space_root, space_id, &current.dispatcher_agent_id, &steps)?;

    let stored = storage.store().revise_plan_run(&RevisePlanCommit {
        space_id: space_id.to_string(),
        plan_run_id: plan_run_id.to_string(),
        operation_id: operation_id.to_string(),
        expected_graph_revision: req.graph_revision,
        reason: req.reason.trim().to_string(),
        nodes: nodes_from_steps(&steps, &current),
        cancelled_nodes: req.cancelled_nodes.clone(),
    })?;

    for run_id in stored.result.child_run_ids {
        let runtime = runtime.clone();
        cancel_child(runtime, run_id);
    }
    if let Some(event) = stored.event
        && let Ok(handle) = tokio::runtime::Handle::try_current()
    {
        let hub = hub.clone();
        handle.spawn(async move {
            hub.publish(event).await;
        });
    }
    if stored.result.replayed {
        return Ok(stored.result.snapshot);
    }
    schedule_ready_work(storage, hub, runtime, space_id)?;
    storage
        .store()
        .get_plan_run(space_id, plan_run_id)?
        .ok_or_else(|| anyhow::anyhow!("revised plan run missing"))
}

fn cancel_child(runtime: Arc<dyn Runtime>, run_id: String) {
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            runtime.cancel(&run_id).await;
        });
    }
}

fn steps_from_inline(nodes: &[InlinePlanNode]) -> Result<Vec<PlanStep>> {
    if nodes.len() < MIN_STEPS || nodes.len() > MAX_STEPS {
        bail!(
            "plan must contain {MIN_STEPS}-{MAX_STEPS} steps, got {}",
            nodes.len()
        );
    }
    let mut steps = Vec::with_capacity(nodes.len());
    for node in nodes {
        if !is_stable_id(&node.id) {
            bail!("invalid step id `{}`", node.id);
        }
        if !is_stable_id(&node.agent) {
            bail!("invalid agent id `{}`", node.agent);
        }
        let Some(phase) = PlanPhase::parse(&node.phase) else {
            bail!("invalid phase `{}` for step `{}`", node.phase, node.id);
        };
        if node.title.trim().is_empty() {
            bail!("step `{}` is missing a title", node.id);
        }
        steps.push(PlanStep {
            id: node.id.clone(),
            phase,
            agent: node.agent.clone(),
            title: node.title.clone(),
            depends_on: node.depends_on.clone(),
            detail: node.detail.clone(),
            artifact: node.artifact.clone(),
        });
    }
    let mut diagnostics = Vec::new();
    super::graph::validate_graph(&steps, &mut diagnostics);
    if !diagnostics.is_empty() {
        let codes: Vec<&str> = diagnostics.iter().map(|d| d.code.as_str()).collect();
        bail!("invalid plan graph: {}", codes.join(", "));
    }
    Ok(steps)
}

fn nodes_from_steps(steps: &[PlanStep], current: &PlanRunSnapshot) -> Vec<NewPlanNode> {
    let depth = current.nodes.first().map(|n| n.depth).unwrap_or(1);
    steps
        .iter()
        .map(|step| {
            let mut ancestry = current.ancestry.clone();
            if ancestry.last().map(String::as_str) != Some(current.dispatcher_agent_id.as_str()) {
                ancestry.push(current.dispatcher_agent_id.clone());
            }
            ancestry.push(step.agent.clone());
            NewPlanNode {
                node_id: step.id.clone(),
                phase: step.phase.as_str().to_string(),
                agent_id: step.agent.clone(),
                title: step.title.clone(),
                detail: step.detail.clone(),
                artifact: step.artifact.clone(),
                depends_on: step.depends_on.clone(),
                state: "blocked".to_string(),
                depth,
                ancestry,
            }
        })
        .collect()
}
