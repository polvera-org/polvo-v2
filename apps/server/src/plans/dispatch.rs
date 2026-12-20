use std::path::Path;

use anyhow::{Result, bail};

use crate::plans::PlanStep;
use crate::plans::launch::schedule_ready_work;
use crate::plans::source::{pin_plan_source, steps_from_parse};
use crate::plans::validate::{authorize_dispatch, child_depth, validate_dispatch_targets};
use crate::spaces::schema::load_and_validate_space;
use crate::turns::Turns;
use crate::types::{
    AgentId, DispatchPlanRequest, NewPlanRun, NodeState, PlanNodeSnapshot, PlanRunSnapshot, SpaceId,
};

pub fn dispatch_plan(
    turns: &Turns,
    space_id: &SpaceId,
    space_root: &Path,
    caller_agent_id: &AgentId,
    req: &DispatchPlanRequest,
) -> Result<PlanRunSnapshot> {
    if req.operation_id.trim().is_empty() {
        bail!("operation_id is required");
    }
    if let Some(existing) = turns
        .storage
        .find_plan_run_by_operation(space_id, req.operation_id.trim())?
    {
        return Ok(existing);
    }

    let authority = authorize_dispatch(
        &turns.storage,
        space_root,
        space_id,
        caller_agent_id,
        req.parent_thread_id.as_ref(),
    )?;
    let bindings = turns.storage.project_folders(space_id);
    let pinned = pin_plan_source(space_root, &bindings, req)?;
    let steps = steps_from_parse(&pinned.parse)?;
    validate_dispatch_targets(space_root, space_id, caller_agent_id, &steps)?;
    let spawned_depth = child_depth(authority.depth)?;

    let new_run = NewPlanRun {
        space_id: space_id.clone(),
        operation_id: req.operation_id.trim().to_string(),
        parent_thread_id: req.parent_thread_id.clone(),
        parent_run_id: req.parent_run_id.clone(),
        dispatcher_agent_id: authority.dispatcher_agent_id,
        root_agent_id: authority.root_agent_id.clone(),
        parent_agent_id: authority.parent_agent_id,
        ancestry: authority.ancestry.clone(),
        depth: authority.depth,
        source_path: pinned.source_path,
        source_revision: pinned.source_revision,
        source_bytes: pinned.source_bytes,
        title: pinned.parse.title.clone().or_else(|| req.title.clone()),
        goal: req.goal.clone().or_else(|| pinned.parse.summary.clone()),
        nodes: nodes_from_steps(&steps, spawned_depth, &authority.ancestry, caller_agent_id),
    };

    let inserted = match turns.storage.insert_plan_run(&new_run) {
        Ok(run) => run,
        Err(_) => {
            if let Some(existing) = turns
                .storage
                .find_plan_run_by_operation(space_id, req.operation_id.trim())?
            {
                return Ok(existing);
            }
            bail!("failed to persist plan run");
        }
    };

    schedule_ready_work(turns, space_id)?;
    turns
        .storage
        .get_plan_run(space_id, &inserted.plan_run_id)?
        .ok_or_else(|| anyhow::anyhow!("plan run missing after launch"))
}

pub fn default_dispatcher(space_root: &Path, space_id: &SpaceId) -> Result<AgentId> {
    Ok(load_and_validate_space(space_root, space_id)?
        .space_yaml
        .main_agent)
}

pub(super) fn nodes_from_steps(
    steps: &[PlanStep],
    depth: u32,
    ancestry: &[AgentId],
    dispatcher: &AgentId,
) -> Vec<PlanNodeSnapshot> {
    steps
        .iter()
        .map(|step| {
            let mut node_ancestry = ancestry.to_vec();
            if node_ancestry.last() != Some(dispatcher) {
                node_ancestry.push(dispatcher.clone());
            }
            node_ancestry.push(step.agent.clone());
            PlanNodeSnapshot {
                node_id: step.id.clone(),
                phase: step.phase.as_str().to_string(),
                agent_id: step.agent.clone(),
                title: step.title.clone(),
                detail: step.detail.clone(),
                artifact: step.artifact.clone(),
                depends_on: step.depends_on.clone(),
                state: NodeState::Blocked,
                child_thread_id: None,
                child_run_id: None,
                attempt_id: None,
                depth,
                ancestry: node_ancestry,
            }
        })
        .collect()
}
