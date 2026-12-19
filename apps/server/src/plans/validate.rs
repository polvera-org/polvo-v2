use std::collections::HashSet;
use std::path::Path;

use anyhow::{Result, bail};

use crate::plans::{PlanStep, is_stable_id};
use crate::spaces::schema::load_and_validate_space;
use crate::storage::PlanStore;
use crate::types::MAX_PLAN_DISPATCH_DEPTH;

pub struct DispatchAuthority {
    pub dispatcher_agent_id: String,
    pub root_agent_id: String,
    pub parent_agent_id: Option<String>,
    pub ancestry: Vec<String>,
    pub depth: u32,
}

pub fn authorize_dispatch(
    store: &dyn PlanStore,
    space_root: &Path,
    space_id: &str,
    caller_agent_id: &str,
    parent_thread_id: Option<&str>,
) -> Result<DispatchAuthority> {
    let loaded = load_and_validate_space(space_root, space_id)?;
    let main_id = loaded.space_yaml.main_agent.clone();
    if caller_agent_id != main_id {
        bail!("only the current main agent may dispatch a plan");
    }
    if let Some(thread_id) = parent_thread_id
        && store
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
        dispatcher_agent_id: caller_agent_id.to_string(),
        root_agent_id: main_id,
        parent_agent_id: None,
        ancestry: vec![caller_agent_id.to_string()],
        depth,
    })
}

pub fn validate_dispatch_targets(
    space_root: &Path,
    space_id: &str,
    dispatcher_agent_id: &str,
    steps: &[PlanStep],
) -> Result<()> {
    let loaded = load_and_validate_space(space_root, space_id)?;
    let known: HashSet<&str> = loaded.agents.iter().map(|a| a.id.as_str()).collect();
    let dispatcher = loaded
        .agents
        .iter()
        .find(|a| a.id == dispatcher_agent_id)
        .ok_or_else(|| anyhow::anyhow!("dispatcher agent not found"))?;
    let allowed: HashSet<&str> = dispatcher
        .delegates
        .iter()
        .map(String::as_str)
        .chain(std::iter::once(dispatcher_agent_id))
        .collect();

    for step in steps {
        if !is_stable_id(&step.id) {
            bail!("invalid step id `{}`", step.id);
        }
        if !is_stable_id(&step.agent) {
            bail!("invalid agent id `{}`", step.agent);
        }
        if !known.contains(step.agent.as_str()) {
            bail!("missing agent `{}` for step `{}`", step.agent, step.id);
        }
        if !allowed.contains(step.agent.as_str()) {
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
