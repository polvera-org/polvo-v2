use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::spaces::schema::load_and_validate_space;
use crate::types::{AgentDetail, AgentId, SpaceId};

#[derive(Debug, Clone)]
pub struct ProjectMountSpec {
    pub project_id: String,
    pub alias: String,
    pub host_path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct LaunchSnapshot {
    pub space_id: SpaceId,
    pub space_root: PathBuf,
    pub agent: AgentDetail,
    /// Every agent of the space, this one included.
    pub team: Vec<AgentDetail>,
    pub is_main_agent: bool,
    pub network: bool,
    pub wiki_dir: PathBuf,
    pub tasks_dir: PathBuf,
    pub workflows_dir: PathBuf,
    pub memory_md: PathBuf,
    pub memory_dir: PathBuf,
    pub projects: Vec<ProjectMountSpec>,
    /// Folder names of the assigned skills that exist.
    pub skills: Vec<String>,
    pub missing_bindings: Vec<String>,
}

/// `agent.yaml` may name a skill as `reports`, `skills/reports` or `skills/reports/SKILL.md`.
pub fn skill_folder_name(skill_ref: &str) -> &str {
    skill_ref
        .trim_start_matches("skills/")
        .trim_end_matches("/SKILL.md")
}

/// Build an immutable launch snapshot for one agent attempt:
/// - ONLY assigned projects and skills (missing local bindings are reported with fix hints; wiki-only needs zero projects)
/// - Own identity (`SOUL.md`, `MEMORY.md`, `memory/`, `log/`)
/// - Shared `wiki/` and `tasks/`
/// - Never includes other agents' directories or the space `.git` directory.
pub fn build_launch_snapshot(
    space_root: &Path,
    local_space_id: &SpaceId,
    agent_id: &AgentId,
    project_bindings: &HashMap<String, PathBuf>,
    bound_credential_aliases: &HashSet<String>,
) -> Result<LaunchSnapshot> {
    let loaded = load_and_validate_space(space_root, local_space_id)?;
    let agent_file = format!("agents/{agent_id}/agent.yaml");
    if let Some(problem) = loaded.diagnostics.iter().find(|item| {
        item.severity == "error" && (item.file == "space.yaml" || item.file == agent_file)
    }) {
        bail!("{}", problem.message);
    }
    let agent = loaded
        .agents
        .iter()
        .find(|a| a.id == *agent_id)
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("agent '{agent_id}' not found in space"))?;

    let mut missing_bindings = Vec::new();
    let mut projects = Vec::new();
    for proj_ref in &agent.projects {
        match project_bindings.get(proj_ref) {
            Some(host_path) if host_path.is_dir() => projects.push(ProjectMountSpec {
                project_id: proj_ref.clone(),
                alias: proj_ref.clone(),
                host_path: host_path.clone(),
            }),
            _ => missing_bindings.push(format!(
                "Project '{proj_ref}' has no folder on this machine, or a link replaced its folder; add it again with the same alias, or remove it from agents/{agent_id}/agent.yaml."
            )),
        }
    }

    let mut skills = Vec::new();
    for skill_ref in &agent.skills {
        let skill = skill_folder_name(skill_ref);
        if space_root
            .join("skills")
            .join(skill)
            .join("SKILL.md")
            .is_file()
        {
            skills.push(skill.to_string());
        } else {
            missing_bindings.push(format!(
                "Skill '{skill_ref}' is missing SKILL.md; restore it or remove it from agents/{agent_id}/agent.yaml."
            ));
        }
    }

    for alias in &agent.credential_aliases {
        if !bound_credential_aliases.contains(alias) {
            missing_bindings.push(format!(
                "Service credential '{alias}' is not bound in this space; configure it in Settings -> Credentials."
            ));
        }
    }

    let wiki_dir = space_root.join("wiki");
    if !wiki_dir.is_dir() {
        bail!("space wiki directory missing: {}", wiki_dir.display());
    }

    let tasks_dir = space_root.join("tasks");
    std::fs::create_dir_all(&tasks_dir)?;
    let workflows_dir = space_root.join("workflows");
    std::fs::create_dir_all(&workflows_dir)?;

    let agent_dir = space_root.join("agents").join(agent.id.as_str());
    let memory_md = agent_dir.join("MEMORY.md");
    let memory_dir = agent_dir.join("memory");
    std::fs::create_dir_all(&memory_dir)?;

    let is_main_agent = agent.is_main;
    Ok(LaunchSnapshot {
        space_id: local_space_id.clone(),
        space_root: std::fs::canonicalize(space_root).unwrap_or_else(|_| space_root.to_path_buf()),
        agent,
        team: loaded.agents,
        is_main_agent,
        network: loaded.space_yaml.network,
        wiki_dir: std::fs::canonicalize(&wiki_dir).unwrap_or(wiki_dir),
        tasks_dir: std::fs::canonicalize(&tasks_dir).unwrap_or(tasks_dir),
        workflows_dir: std::fs::canonicalize(&workflows_dir).unwrap_or(workflows_dir),
        memory_md,
        memory_dir,
        projects,
        skills,
        missing_bindings,
    })
}
