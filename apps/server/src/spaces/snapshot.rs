use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::spaces::schema::load_and_validate_space;
use crate::types::AgentDetail;

#[derive(Debug, Clone)]
pub struct ProjectMountSpec {
    pub project_id: String,
    pub alias: String,
    pub host_path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct SkillMountSpec {
    pub skill_id: String,
    pub host_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct LaunchSnapshot {
    pub space_id: String,
    pub space_root: PathBuf,
    pub agent: AgentDetail,
    pub is_main_agent: bool,
    pub wiki_dir: PathBuf,
    pub memory_md: PathBuf,
    pub memory_dir: PathBuf,
    pub projects: Vec<ProjectMountSpec>,
    pub skills: Vec<SkillMountSpec>,
    pub missing_bindings: Vec<String>,
}

/// `agent.yaml` may name a skill as `reports`, `skills/reports` or `skills/reports/SKILL.md`.
pub fn skill_folder_name(skill_ref: &str) -> &str {
    skill_ref
        .trim_start_matches("skills/")
        .trim_end_matches("/SKILL.md")
}

/// Build an immutable launch snapshot for one agent attempt:
/// - ONLY assigned projects (missing local bindings are reported with fix hints; wiki-only needs zero projects)
/// - ONLY configured skills
/// - Own identity (`SOUL.md`, `MEMORY.md`, `memory/`)
/// - Shared `wiki/`
/// - Never includes other agents' directories or the space `.git` directory.
pub fn build_launch_snapshot(
    space_root: &Path,
    local_space_id: &str,
    agent_id: &str,
    project_bindings: &HashMap<String, PathBuf>,
    bound_credential_aliases: &HashSet<String>,
) -> Result<LaunchSnapshot> {
    let loaded = load_and_validate_space(space_root, local_space_id)?;
    let agent = loaded
        .agents
        .into_iter()
        .find(|a| a.id == agent_id)
        .ok_or_else(|| anyhow::anyhow!("agent '{agent_id}' not found in space"))?;

    let mut missing_bindings = Vec::new();
    let mut projects = Vec::new();
    for proj_ref in &agent.projects {
        if let Some(host_path) = project_bindings.get(proj_ref) {
            if host_path.is_dir() {
                projects.push(ProjectMountSpec {
                    project_id: proj_ref.clone(),
                    alias: proj_ref.clone(),
                    host_path: std::fs::canonicalize(host_path)
                        .unwrap_or_else(|_| host_path.clone()),
                });
            } else {
                missing_bindings.push(format!(
                    "Project '{proj_ref}' local path is missing; re-attach it in Settings -> Space."
                ));
            }
        } else {
            missing_bindings.push(format!(
                "Project '{proj_ref}' is not bound on this machine; attach its local folder in Settings -> Space."
            ));
        }
    }

    let mut skills = Vec::new();
    for skill_ref in &agent.skills {
        let skill_id = skill_folder_name(skill_ref).to_string();
        let host_dir = space_root.join("skills").join(&skill_id);
        if host_dir.join("SKILL.md").is_file() {
            skills.push(SkillMountSpec {
                skill_id,
                host_dir: std::fs::canonicalize(&host_dir).unwrap_or(host_dir),
            });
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

    let agent_dir = space_root.join("agents").join(&agent.id);
    let memory_md = agent_dir.join("MEMORY.md");
    let memory_dir = agent_dir.join("memory");
    std::fs::create_dir_all(&memory_dir)?;

    let is_main_agent = agent.is_main;
    Ok(LaunchSnapshot {
        space_id: local_space_id.to_string(),
        space_root: std::fs::canonicalize(space_root).unwrap_or_else(|_| space_root.to_path_buf()),
        agent,
        is_main_agent,
        wiki_dir: std::fs::canonicalize(&wiki_dir).unwrap_or(wiki_dir),
        memory_md,
        memory_dir,
        projects,
        skills,
        missing_bindings,
    })
}
