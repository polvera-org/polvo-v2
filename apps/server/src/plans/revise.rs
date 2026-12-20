use std::path::Path;

use anyhow::{Result, bail};

use crate::plans::launch::schedule_ready_work;
use crate::plans::validate::{authorize_dispatch, validate_dispatch_targets};
use crate::plans::{MAX_STEPS, MIN_STEPS, PlanPhase, PlanStep, is_stable_id};
use crate::turns::Turns;
use crate::types::{
    AgentId, InlinePlanNode, NewPlanNode, NodeState, PlanRunId, PlanRunSnapshot, PlanState,
    RevisePlanCommit, RevisePlanRequest, SpaceId,
};

pub fn revise_plan(
    turns: &Turns,
    space_id: &SpaceId,
    space_root: &Path,
    caller_agent_id: &AgentId,
    plan_run_id: &PlanRunId,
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
        turns
            .storage
            .find_plan_revision_by_operation(space_id, plan_run_id, operation_id)?
    {
        return Ok(existing);
    }

    let current = turns
        .storage
        .get_plan_run(space_id, plan_run_id)?
        .ok_or_else(|| anyhow::anyhow!("plan run not found"))?;
    if current.status == PlanState::Cancelled {
        bail!("cancelled plan runs cannot be revised");
    }
    if req.graph_revision != current.graph_revision {
        bail!("stale graph revision");
    }

    authorize_dispatch(
        &turns.storage,
        space_root,
        space_id,
        caller_agent_id,
        current.parent_thread_id.as_ref(),
    )?;
    let steps = steps_from_inline(&req.nodes)?;
    validate_dispatch_targets(space_root, space_id, &current.dispatcher_agent_id, &steps)?;

    let stored = turns.storage.revise_plan_run(&RevisePlanCommit {
        space_id: space_id.clone(),
        plan_run_id: plan_run_id.clone(),
        operation_id: operation_id.to_string(),
        expected_graph_revision: req.graph_revision,
        reason: req.reason.trim().to_string(),
        nodes: nodes_from_steps(&steps, &current),
        cancelled_nodes: req.cancelled_nodes.clone(),
    })?;

    for run_id in stored.result.child_run_ids {
        let runtime = turns.runtime.clone();
        tokio::spawn(async move { runtime.cancel(&run_id).await });
    }
    if let Some(event) = stored.event {
        let hub = turns.hub.clone();
        tokio::spawn(async move { hub.publish(event).await });
    }
    if stored.result.replayed {
        return Ok(stored.result.snapshot);
    }
    schedule_ready_work(turns, space_id)?;
    turns
        .storage
        .get_plan_run(space_id, plan_run_id)?
        .ok_or_else(|| anyhow::anyhow!("revised plan run missing"))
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
        if !is_stable_id(node.id.as_str()) {
            bail!("invalid step id `{}`", node.id);
        }
        if !is_stable_id(node.agent.as_str()) {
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
            if ancestry.last() != Some(&current.dispatcher_agent_id) {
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
                state: NodeState::Blocked,
                depth,
                ancestry,
            }
        })
        .collect()
}
