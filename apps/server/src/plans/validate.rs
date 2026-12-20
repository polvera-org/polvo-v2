use std::collections::HashSet;
use std::path::Path;

use anyhow::{Result, bail};

use crate::plans::{PlanStep, is_stable_id};
use crate::spaces::schema::load_and_validate_space;
use crate::storage::Storage;
use crate::types::{AgentId, MAX_PLAN_DISPATCH_DEPTH, SpaceId, ThreadId};

pub struct DispatchAuthority {
    pub dispatcher_agent_id: AgentId,
    pub root_agent_id: AgentId,
    pub parent_agent_id: Option<AgentId>,
    pub ancestry: Vec<AgentId>,
    pub depth: u32,
}

pub fn authorize_dispatch(
    storage: &Storage,
    space_root: &Path,
    space_id: &SpaceId,
    caller_agent_id: &AgentId,
    parent_thread_id: Option<&ThreadId>,
) -> Result<DispatchAuthority> {
    let loaded = load_and_validate_space(space_root, space_id)?;
    let main_id = loaded.space_yaml.main_agent.clone();
    if *caller_agent_id != main_id {
        bail!("only the current main agent may dispatch a plan");
    }
    if let Some(thread_id) = parent_thread_id
        && storage
            .find_attempt_by_child_thread(space_id, thread_id)?
            .is_some()
    {
        bail!("nested plan execution is not enabled");
    }
    let depth = 0;
    if depth > MAX_PLAN_DISPATCH_DEPTH {
        bail!("plan dispatch depth {depth} exceeds the current limit");
    }
    Ok(DispatchAuthority {
        dispatcher_agent_id: caller_agent_id.clone(),
        root_agent_id: main_id,
        parent_agent_id: None,
        ancestry: vec![caller_agent_id.clone()],
        depth,
    })
}

pub fn validate_dispatch_targets(
    space_root: &Path,
    space_id: &SpaceId,
    dispatcher_agent_id: &AgentId,
    steps: &[PlanStep],
) -> Result<()> {
    let loaded = load_and_validate_space(space_root, space_id)?;
    let known: HashSet<&AgentId> = loaded.agents.iter().map(|a| &a.id).collect();
    let dispatcher = loaded
        .agents
        .iter()
        .find(|a| a.id == *dispatcher_agent_id)
        .ok_or_else(|| anyhow::anyhow!("dispatcher agent not found"))?;
    let allowed: HashSet<&AgentId> = dispatcher
        .delegates
        .iter()
        .chain(std::iter::once(dispatcher_agent_id))
        .collect();

    for step in steps {
        if !is_stable_id(step.id.as_str()) {
            bail!("invalid step id `{}`", step.id);
        }
        if !is_stable_id(step.agent.as_str()) {
            bail!("invalid agent id `{}`", step.agent);
        }
        if !known.contains(&step.agent) {
            bail!("missing agent `{}` for step `{}`", step.agent, step.id);
        }
        if !allowed.contains(&step.agent) {
            bail!(
                "agent `{dispatcher_agent_id}` cannot delegate to `{}`",
                step.agent
            );
        }
    }
    Ok(())
}

pub fn child_depth(parent_depth: u32) -> Result<u32> {
    let depth = parent_depth + 1;
    if depth > MAX_PLAN_DISPATCH_DEPTH {
        bail!("nested plan execution is not enabled");
    }
    Ok(depth)
}
