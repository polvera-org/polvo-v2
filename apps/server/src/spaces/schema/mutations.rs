use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, bail};
use uuid::Uuid;

use super::models::{AgentYaml, ProjectYaml, SpaceYaml, atomic_write, sha256_hex, slugify_id};
use crate::spaces::fs::SpaceFsError;
use crate::types::{AgentDetail, CreateAgentRequest};


/// Atomically promote another existing agent to `main_agent` in `space.yaml`.
pub fn promote_main_agent(root: &Path, new_main_id: &str) -> Result<SpaceYaml> {
    let target_yaml = root.join("agents").join(new_main_id).join("agent.yaml");
    if !target_yaml.is_file() {
        bail!("cannot promote unknown agent '{new_main_id}' to main_agent");
    }
    let space_yaml_path = root.join("space.yaml");
    let raw = std::fs::read_to_string(&space_yaml_path)?;
    let mut sy: SpaceYaml = serde_yaml::from_str(&raw)?;
    sy.main_agent = new_main_id.to_string();
    atomic_write(&space_yaml_path, serde_yaml::to_string(&sy)?.as_bytes())?;
    Ok(sy)
}

/// Update space title or default_model in `space.yaml`, preserving extra fields.
pub fn update_space_yaml(
    root: &Path,
    title: Option<&str>,
    default_model: Option<&str>,
    main_agent_id: Option<&str>,
) -> Result<SpaceYaml> {
    if let Some(new_main) = main_agent_id {
        let target_yaml = root.join("agents").join(new_main).join("agent.yaml");
        if !target_yaml.is_file() {
            bail!("cannot promote unknown agent '{new_main}' to main_agent");
        }
    }
    let space_yaml_path = root.join("space.yaml");
    let raw = std::fs::read_to_string(&space_yaml_path)?;
    let mut sy: SpaceYaml = serde_yaml::from_str(&raw)?;
    if let Some(t) = title {
        if !t.trim().is_empty() {
            sy.title = t.trim().to_string();
        }
    }
    if let Some(m) = default_model {
        if !m.trim().is_empty() {
            sy.default_model = m.trim().to_string();
        }
    }
    if let Some(new_main) = main_agent_id {
        sy.main_agent = new_main.to_string();
    }
    atomic_write(&space_yaml_path, serde_yaml::to_string(&sy)?.as_bytes())?;
    Ok(sy)
}

/// Stage a complete new agent directory inside `.polvo-tmp/` then publish atomically to `agents/<id>`.
pub fn stage_and_publish_agent(
    root: &Path,
    local_space_id: &str,
    req: &CreateAgentRequest,
) -> Result<AgentDetail> {
    let clean_name = req.name.trim();
    if clean_name.is_empty() {
        bail!("agent name must not be empty");
    }

    let base_slug = slugify_id(clean_name);
    let agents_dir = root.join("agents");
    std::fs::create_dir_all(&agents_dir)?;

    let mut candidate = base_slug.clone();
    let mut suffix = 2u32;
    while agents_dir.join(&candidate).exists() {
        candidate = format!("{base_slug}-{suffix}");
        suffix += 1;
    }

    let space_yaml: SpaceYaml = serde_yaml::from_str(&std::fs::read_to_string(root.join("space.yaml"))?)?;
    let use_default = req.model.as_deref().map(str::trim).unwrap_or("").is_empty();
    let model = if use_default {
        space_yaml.default_model.clone()
    } else {
        req.model.clone().unwrap_or_else(|| space_yaml.default_model.clone())
    };

    let agent_yaml = AgentYaml {
        id: candidate.clone(),
        name: clean_name.to_string(),
        role: req
            .role
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Specialist")
            .to_string(),
        color: req
            .color
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("#ad9df8")
            .to_string(),
        shape: req.shape.clone(),
        avatar: None,
        model: model.clone(),
        use_default_model: use_default,
        account_alias: None,
        skills: Vec::new(),
        projects: Vec::new(),
        delegates: Vec::new(),
        credential_aliases: Vec::new(),
        extra: BTreeMap::new(),
    };

    let soul_text = req
        .soul
        .clone()
        .unwrap_or_else(|| format!("# {clean_name}\n\nFocus on clear, well-tested work.\n"));

    // Stage complete directory in .polvo-tmp before publishing
    let tmp_root = root.join(".polvo-tmp");
    std::fs::create_dir_all(&tmp_root)?;
    let stage_dir = tmp_root.join(format!("agent-{}-{}", candidate, Uuid::new_v4().simple()));
    std::fs::create_dir_all(stage_dir.join("memory"))?;

    let yaml_bytes = serde_yaml::to_string(&agent_yaml)?.into_bytes();
    std::fs::write(stage_dir.join("agent.yaml"), &yaml_bytes)?;
    std::fs::write(stage_dir.join("SOUL.md"), soul_text.as_bytes())?;
    std::fs::write(stage_dir.join("MEMORY.md"), b"# Memory\n")?;
    std::fs::write(stage_dir.join("memory/.gitkeep"), b"")?;

    let dest = agents_dir.join(&candidate);
    std::fs::rename(&stage_dir, &dest).with_context(|| {
        let _ = std::fs::remove_dir_all(&stage_dir);
        format!("failed to publish agent directory {}", dest.display())
    })?;

    Ok(AgentDetail {
        id: candidate,
        space_id: local_space_id.to_string(),
        name: agent_yaml.name,
        role: agent_yaml.role,
        is_main: false,
        color: agent_yaml.color,
        shape: agent_yaml.shape,
        avatar: None,
        model,
        use_default_model: use_default,
        account_alias: None,
        skills: Vec::new(),
        projects: Vec::new(),
        delegates: Vec::new(),
        credential_aliases: Vec::new(),
        soul: soul_text.clone(),
        soul_revision: sha256_hex(soul_text.as_bytes()),
        yaml_revision: sha256_hex(&yaml_bytes),
        profile_id: None,
    })
}

/// Delete a non-main agent directory; strictly rejects deleting the current `main_agent`.
pub fn delete_agent_dir(root: &Path, agent_id: &str) -> std::result::Result<(), SpaceFsError> {
    let space_yaml_path = root.join("space.yaml");
    let raw = std::fs::read_to_string(&space_yaml_path)?;
    let sy: SpaceYaml = serde_yaml::from_str(&raw)
        .map_err(|e| SpaceFsError::InvalidConfig(format!("invalid space.yaml: {e}")))?;

    if sy.main_agent == agent_id {
        return Err(SpaceFsError::MainAgentProtected);
    }

    let agent_dir = root.join("agents").join(agent_id);
    if !agent_dir.is_dir() {
        return Err(SpaceFsError::NotFound);
    }

    std::fs::remove_dir_all(&agent_dir)?;
    Ok(())
}

/// Write a portable `projects/<id>.yaml` (never contains local host paths).
pub fn write_project_yaml(root: &Path, project: &ProjectYaml) -> Result<()> {
    let path = root.join("projects").join(format!("{}.yaml", project.id));
    atomic_write(&path, serde_yaml::to_string(project)?.as_bytes())?;
    Ok(())
}
