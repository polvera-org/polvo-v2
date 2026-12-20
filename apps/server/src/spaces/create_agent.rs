use std::path::Path;

use anyhow::{Result, bail};
use serde::Serialize;

use crate::spaces::git::checkpoint_space;
use crate::spaces::lock::lock_agent_files;
use crate::spaces::schema::{
    AgentYaml, atomic_write, load_and_validate_space, slugify_id, stage_and_publish_agent,
};
use crate::storage::Storage;
use crate::types::{AgentDetail, CreateAgentRequest};

/// Inspected team roster used before creating a specialist.
#[derive(Debug, Clone, Serialize)]
pub struct TeamCapabilities {
    pub main_agent_id: String,
    pub default_model: String,
    pub agents: Vec<AgentCapability>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentCapability {
    pub id: String,
    pub name: String,
    pub role: String,
    pub is_main: bool,
    pub skills: Vec<String>,
    pub projects: Vec<String>,
    pub delegates: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct CreateSpecialistOutcome {
    pub agent: AgentDetail,
    pub created: bool,
    pub delegated_from: String,
    pub checkpoint: Option<String>,
}

/// List existing agents, skills, projects and delegation edges.
pub fn inspect_team_capabilities(root: &Path, space_id: &str) -> Result<TeamCapabilities> {
    let loaded = load_and_validate_space(root, space_id)?;
    Ok(TeamCapabilities {
        main_agent_id: loaded.space_yaml.main_agent.clone(),
        default_model: loaded.space_yaml.default_model.clone(),
        agents: loaded
            .agents
            .into_iter()
            .map(|a| AgentCapability {
                id: a.id,
                name: a.name,
                role: a.role,
                is_main: a.is_main,
                skills: a.skills,
                projects: a.projects,
                delegates: a.delegates,
            })
            .collect(),
    })
}

pub fn caller_is_main_agent(root: &Path, space_id: &str, agent_id: &str) -> bool {
    load_and_validate_space(root, space_id)
        .map(|loaded| loaded.space_yaml.main_agent == agent_id)
        .unwrap_or(false)
}

/// Create a specialist with a stable id, or return the existing agent unchanged.
///
/// Records the new folder and the main-agent delegation edge together, then
/// checkpoints once. Never rewrites an existing agent's SOUL or yaml, and never
/// edits the main agent's core settings besides appending the delegation edge.
pub fn create_specialist_agent(
    root: &Path,
    space_id: &str,
    caller_id: &str,
    req: &CreateAgentRequest,
    storage: Option<&Storage>,
) -> Result<CreateSpecialistOutcome> {
    if !caller_is_main_agent(root, space_id, caller_id) {
        bail!("only the main agent can create specialists");
    }

    let _guard = lock_agent_files(root);
    let loaded = load_and_validate_space(root, space_id)?;
    let main_id = loaded.space_yaml.main_agent.clone();
    let stable_id = resolve_stable_id(req)?;
    if stable_id == main_id {
        bail!("creating an agent cannot rewrite the main agent");
    }

    let existing = loaded.agents.iter().find(|a| a.id == stable_id).cloned();
    let (agent, created) = if let Some(agent) = existing {
        (agent, false)
    } else if root.join("agents").join(&stable_id).exists() {
        bail!("agent '{stable_id}' already exists and cannot be overwritten");
    } else {
        let mut publish_req = req.clone();
        publish_req.id = Some(stable_id.clone());
        if publish_req
            .character_seed
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .is_empty()
        {
            publish_req.character_seed = Some(stable_id.clone());
        }
        match stage_and_publish_agent(root, space_id, &publish_req) {
            Ok(agent) => (agent, true),
            Err(err) => {
                if let Some(agent) = load_existing_agent(root, space_id, &stable_id) {
                    (agent, false)
                } else {
                    return Err(err);
                }
            }
        }
    };

    let delegation_changed = record_main_delegation(root, &main_id, &agent.id)?;
    let checkpoint = if created || delegation_changed {
        checkpoint_created_member(root, caller_id, &agent, &main_id)?
    } else {
        None
    };

    if let Some(storage) = storage {
        let reloaded = load_and_validate_space(root, space_id)?;
        let pairs: Vec<(String, String)> = reloaded
            .agents
            .iter()
            .map(|a| (a.id.clone(), a.name.clone()))
            .collect();
        let _ = storage.sync_space_agents(space_id, &pairs);
    }

    let agent = load_existing_agent(root, space_id, &agent.id).unwrap_or(agent);
    Ok(CreateSpecialistOutcome {
        agent,
        created,
        delegated_from: main_id,
        checkpoint,
    })
}

fn resolve_stable_id(req: &CreateAgentRequest) -> Result<String> {
    let clean_name = req.name.trim();
    if clean_name.is_empty() {
        bail!("agent name must not be empty");
    }
    let raw = req
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(clean_name);
    let id = slugify_id(raw);
    if id.is_empty() || id.contains('/') || id.contains('\\') || id.contains("..") {
        bail!("agent id '{raw}' is not a valid stable id");
    }
    Ok(id)
}

fn load_existing_agent(root: &Path, space_id: &str, agent_id: &str) -> Option<AgentDetail> {
    load_and_validate_space(root, space_id)
        .ok()?
        .agents
        .into_iter()
        .find(|a| a.id == agent_id)
}

/// Append `member_id` to the main agent's delegates. Returns true when yaml changed.
/// The caller holds `lock_agent_files`.
pub fn record_main_delegation(root: &Path, main_id: &str, member_id: &str) -> Result<bool> {
    if main_id == member_id {
        return Ok(false);
    }
    let yaml_path = root.join("agents").join(main_id).join("agent.yaml");
    let raw = std::fs::read_to_string(&yaml_path)?;
    let mut ay: AgentYaml = serde_yaml::from_str(&raw)?;
    if ay.delegates.iter().any(|d| d == member_id) {
        return Ok(false);
    }
    ay.delegates.push(member_id.to_string());
    atomic_write(&yaml_path, serde_yaml::to_string(&ay)?.as_bytes())?;
    Ok(true)
}

fn checkpoint_created_member(
    root: &Path,
    actor: &str,
    agent: &AgentDetail,
    main_id: &str,
) -> Result<Option<String>> {
    let agent_rel = format!("agents/{}", agent.id);
    let main_yaml = format!("agents/{main_id}/agent.yaml");
    checkpoint_space(
        root,
        actor,
        &format!("Add agent {}", agent.name),
        Some(&[agent_rel.as_str(), main_yaml.as_str()]),
    )
}
