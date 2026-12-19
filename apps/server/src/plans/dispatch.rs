use std::path::Path;
use std::sync::Arc;

use anyhow::{Result, bail};

use crate::events::EventHub;
use crate::plans::PlanStep;
use crate::plans::launch::launch_ready_nodes;
use crate::plans::source::{pin_plan_source, steps_from_parse};
use crate::plans::validate::{authorize_dispatch, child_depth, validate_dispatch_targets};
use crate::runtime::Runtime;
use crate::spaces::schema::load_and_validate_space;
use crate::storage::Storage;
use crate::types::{DispatchPlanRequest, NewPlanNode, NewPlanRun, PlanRunSnapshot};

pub fn dispatch_plan(
    storage: &Storage,
    hub: &EventHub,
    runtime: Arc<dyn Runtime>,
    space_id: &str,
    space_root: &Path,
    caller_agent_id: &str,
    req: &DispatchPlanRequest,
) -> Result<PlanRunSnapshot> {
    if req.operation_id.trim().is_empty() {
        bail!("operation_id is required");
    }
    if let Some(existing) = storage
        .store()
        .find_plan_run_by_operation(space_id, req.operation_id.trim())?
    {
        return Ok(existing);
    }

    let authority = authorize_dispatch(
        storage.store(),
        space_root,
        space_id,
        caller_agent_id,
        req.parent_thread_id.as_deref(),
    )?;
    let bindings = project_binding_map(storage, space_id);
    let pinned = pin_plan_source(space_root, &bindings, req)?;
    let steps = steps_from_parse(&pinned.parse)?;
    validate_dispatch_targets(space_root, space_id, caller_agent_id, &steps)?;
    let spawned_depth = child_depth(authority.depth)?;

    let new_run = NewPlanRun {
        space_id: space_id.to_string(),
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

    let inserted = match storage.store().insert_plan_run(&new_run) {
        Ok(run) => run,
        Err(_) => {
            if let Some(existing) = storage
                .store()
                .find_plan_run_by_operation(space_id, req.operation_id.trim())?
            {
                return Ok(existing);
            }
            bail!("failed to persist plan run");
        }
    };

    launch_ready_nodes(storage, hub, runtime, space_id, &inserted.plan_run_id)
}

fn project_binding_map(
    storage: &Storage,
    space_id: &str,
) -> std::collections::HashMap<String, std::path::PathBuf> {
    let mut map = std::collections::HashMap::new();
    if let Ok(rows) = storage.list_project_bindings(space_id) {
        for (_pid, alias, local_path, _kind) in rows {
            map.insert(alias, std::path::PathBuf::from(local_path));
        }
    }
    map
}

pub fn default_dispatcher(space_root: &Path, space_id: &str) -> Result<String> {
    Ok(load_and_validate_space(space_root, space_id)?
        .space_yaml
        .main_agent)
}

fn nodes_from_steps(
    steps: &[PlanStep],
    depth: u32,
    ancestry: &[String],
    dispatcher: &str,
) -> Vec<NewPlanNode> {
    steps
        .iter()
        .map(|step| {
            let mut node_ancestry = ancestry.to_vec();
            if node_ancestry.last().map(String::as_str) != Some(dispatcher) {
                node_ancestry.push(dispatcher.to_string());
            }
            node_ancestry.push(step.agent.clone());
            NewPlanNode {
                node_id: step.id.clone(),
                phase: step.phase.as_str().to_string(),
                agent_id: step.agent.clone(),
                title: step.title.clone(),
                detail: step.detail.clone(),
                artifact: step.artifact.clone(),
                depends_on: step.depends_on.clone(),
                state: if step.depends_on.is_empty() {
                    "ready".to_string()
                } else {
                    "blocked".to_string()
                },
                depth,
                ancestry: node_ancestry,
            }
        })
        .collect()
}
