//! A workflow that an event starts. Agents write the files in `workflows/`, so the owner approves
//! the exact content of one, and only that content runs.

use std::path::Path;

use anyhow::{Context, Result};
use sandcrab_workflow::Workflow;

use super::{SavedWorkflow, agents_of, check_actions, saved_workflow};
use crate::spaces::schema::{LoadedSpace, load_and_validate_space};
use crate::turns::Turns;
use crate::types::{
    API_VERSION, AgentDetail, AgentId, AgentReach, EventSubscription, SpaceId, WorkflowName,
    WorkflowReview,
};

/// Why an event waits instead of starting its workflow.
#[derive(Debug)]
pub enum NotApproved {
    /// The file is not the one that the owner approved.
    Changed,
    /// The file is gone, or something that it needs is. Words for the owner.
    Unusable(String),
}

/// The workflow of a subscription, if its file still is what the owner approved and it can run
/// now. What this returns was read once, so it is the content whose hash was compared.
pub fn approved_workflow(
    turns: &Turns,
    space_id: &SpaceId,
    root: &Path,
    subscription: &EventSubscription,
) -> Result<Workflow, NotApproved> {
    let unusable = |err: anyhow::Error| NotApproved::Unusable(format!("{err:#}"));
    let saved = saved_workflow(space_id, root, &subscription.workflow).map_err(unusable)?;
    if saved.sha256 != subscription.approved_sha256 {
        return Err(NotApproved::Changed);
    }
    let checked = check(turns, space_id, root, &saved, &subscription.agent_id);
    checked.map(|checked| checked.workflow).map_err(unusable)
}

/// What the owner reads before a workflow is turned on for an event, with `agent_id` as the agent
/// of the chat. Fails for a workflow that cannot run.
pub fn review(
    turns: &Turns,
    space_id: &SpaceId,
    root: &Path,
    name: &WorkflowName,
    agent_id: &AgentId,
) -> Result<WorkflowReview> {
    let saved = saved_workflow(space_id, root, name)?;
    let Checked { space, agents, .. } = check(turns, space_id, root, &saved, agent_id)?;
    let storage = &turns.storage;
    let connected = storage.connected_extensions(space_id)?;
    Ok(WorkflowReview {
        v: API_VERSION,
        text: saved.text,
        sha256: saved.sha256,
        network: space.space_yaml.network,
        git_host: storage.get_space_git_auth(space_id)?.provider_host,
        // Every saved id was one when it was saved.
        extensions: connected.iter().filter_map(|id| id.parse().ok()).collect(),
        agents: agents.into_iter().map(reach).collect(),
    })
}

struct Checked {
    workflow: Workflow,
    space: LoadedSpace,
    /// The agent of the chat, then every other agent that a step names.
    agents: Vec<AgentDetail>,
}

fn check(
    turns: &Turns,
    space_id: &SpaceId,
    root: &Path,
    saved: &SavedWorkflow,
    agent_id: &AgentId,
) -> Result<Checked> {
    let workflow = saved.read()?;
    let space = load_and_validate_space(root, space_id)?;
    let mut agents: Vec<AgentDetail> = Vec::new();
    // The owner approves the workflow, so its steps are not limited to the `delegates` of the
    // agent, as those of a workflow that an agent starts are.
    for id in std::iter::once(agent_id.clone()).chain(agents_of(&workflow)?) {
        if agents.iter().any(|agent| agent.id == id) {
            continue;
        }
        let found = space.agents.iter().find(|agent| agent.id == id);
        agents.push(
            found
                .with_context(|| format!("missing agent `{id}`"))?
                .clone(),
        );
    }
    check_actions(turns, space_id, &workflow)?;
    Ok(Checked {
        workflow,
        space,
        agents,
    })
}

fn reach(agent: AgentDetail) -> AgentReach {
    AgentReach {
        id: agent.id,
        name: agent.name,
        projects: agent.projects,
        credentials: agent.credential_aliases,
        skills: agent.skills,
    }
}
