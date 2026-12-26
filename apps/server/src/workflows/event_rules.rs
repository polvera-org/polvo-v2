//! A workflow that an event starts. Agents write the files in `workflows/`, so the owner approves
//! the exact content of one, and only that content runs.

use std::path::Path;

use anyhow::{Context, Result, bail};
use sandcrab_workflow::Workflow;
use serde_json::Value;

use super::check_steps;
use super::saved::{SavedWorkflow, saved_workflow};
use crate::spaces::agent_ids::load_with_agent_rows;
use crate::spaces::schema::LoadedSpace;
use crate::turns::Turns;
use crate::types::{
    API_VERSION, AgentDetail, AgentId, AgentReach, EventName, EventSubscription, SpaceId,
    WorkflowName, WorkflowReview, is_hidden,
};

/// Why an event waits instead of starting its workflow.
#[derive(Debug)]
pub enum NotApproved {
    /// The file is not the one that the owner approved, or an agent made one of its agents anew.
    Changed,
    /// It cannot run, or it holds what the owner could not see. Words for the owner.
    Unusable(String),
}

/// A workflow whose content the owner approved. Only [`approved_workflow`] makes one, so what
/// asks for this type cannot start a file that nobody compared with the approval:
///
/// ```compile_fail
/// let workflow = sandcrab_workflow::Workflow::from_yaml("steps: []").unwrap();
/// let approved = polvo::workflows::ApprovedWorkflow { workflow };
/// ```
#[derive(Debug)]
pub struct ApprovedWorkflow {
    pub(super) workflow: Workflow,
    /// The owner approved it for this event, in this space, with this agent for the chat.
    pub(super) event: EventName,
    pub(super) space_id: SpaceId,
    pub(super) agent_id: AgentId,
}

/// The workflow of a subscription, if its file still is what the owner approved and it can run
/// now. What this returns was read once, so it is the content whose hash was compared.
pub fn approved_workflow(
    turns: &Turns,
    space_id: &SpaceId,
    root: &Path,
    subscription: &EventSubscription,
) -> Result<ApprovedWorkflow, NotApproved> {
    let unusable = |err: anyhow::Error| NotApproved::Unusable(format!("{err:#}"));
    let saved = saved_workflow(space_id, root, &subscription.workflow).map_err(unusable)?;
    if saved.sha256 != subscription.approved_sha256 {
        return Err(NotApproved::Changed);
    }
    let checked = check(turns, space_id, root, &saved, &subscription.agent_id);
    let workflow = checked.map_err(unusable)?.workflow;
    Ok(ApprovedWorkflow {
        workflow,
        event: subscription.event.clone(),
        space_id: space_id.clone(),
        agent_id: subscription.agent_id.clone(),
    })
}

/// What the owner reads before a workflow is turned on for an event, with `agent_id` as the agent
/// of the chat. Fails for a workflow that cannot run, or that shows less than it holds.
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
    check_visible(saved)?;
    let workflow = saved.read()?;
    check_decoded(saved, &workflow)?;
    let space = load_with_agent_rows(&turns.storage, root, space_id)?;
    let mut agents: Vec<AgentDetail> = Vec::new();
    let named = check_steps(turns, space_id, &workflow)?;
    // The owner approves the workflow, so its steps are not limited to the `delegates` of the
    // agent, as those of a workflow that an agent starts are.
    for id in std::iter::once(agent_id.clone()).chain(named) {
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
    Ok(Checked {
        workflow,
        space,
        agents,
    })
}

/// The owner approves what they read, and an agent reads every character. So a file with one that
/// a page does not show is refused.
fn check_visible(saved: &SavedWorkflow) -> Result<()> {
    // `lines` takes a `\r` only before a `\n`. YAML ends a line at any other one, a page does not.
    for (index, line) in saved.text.lines().enumerate() {
        if let Some(c) = line.chars().find(|c| is_hidden(*c) && *c != '\t') {
            bail!(
                "workflows/{}.yaml has an invisible character on line {} (U+{:04X}). Remove it, so \
                 that you can read all that the agents will read",
                saved.name,
                index + 1,
                u32::from(c)
            );
        }
    }
    Ok(())
}

/// The same for the text that the file stands for: in double quotes, YAML turns a code such as
/// `\U000E0073` into the character itself. The owner sees the code, an agent gets the character.
fn check_decoded(saved: &SavedWorkflow, workflow: &Workflow) -> Result<()> {
    if let Some(c) = hidden_in(&serde_json::to_value(workflow)?) {
        bail!(
            "workflows/{}.yaml has a code for an invisible character (U+{:04X}). Remove it, so \
             that you can read all that the agents will read",
            saved.name,
            u32::from(c)
        );
    }
    Ok(())
}

/// The first invisible character in the texts and keys of `value`, other than a new line or a tab.
fn hidden_in(value: &Value) -> Option<char> {
    let in_text = |text: &str| {
        text.chars()
            .find(|c| is_hidden(*c) && !matches!(c, '\n' | '\t'))
    };
    match value {
        Value::String(text) => in_text(text),
        Value::Array(items) => items.iter().find_map(hidden_in),
        Value::Object(fields) => fields
            .iter()
            .find_map(|(key, value)| in_text(key).or_else(|| hidden_in(value))),
        Value::Null | Value::Bool(_) | Value::Number(_) => None,
    }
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
