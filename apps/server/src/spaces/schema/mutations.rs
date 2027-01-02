use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, bail};
use uuid::Uuid;

use super::models::{AgentYaml, ProjectYaml, SpaceYaml, atomic_write, sha256_hex, slugify_id};
use crate::spaces::fs::SpaceFsError;
use crate::types::{AgentDetail, AgentId, CreateAgentRequest, SpaceId};

/// Why no agent is called `owner`.
pub(crate) const NAME_OF_THE_OWNER: &str =
    "In tasks and comments, 'owner' means the owner of the space. Choose another name.";

/// Atomically promote another existing agent to `main_agent` in `space.yaml`.
pub fn promote_main_agent(root: &Path, new_main_id: &AgentId) -> Result<SpaceYaml> {
    let target_yaml = root
        .join("agents")
        .join(new_main_id.as_str())
        .join("agent.yaml");
    if !target_yaml.is_file() {
        bail!("cannot promote unknown agent '{new_main_id}' to main_agent");
    }
    let space_yaml_path = root.join("space.yaml");
    let raw = std::fs::read_to_string(&space_yaml_path)?;
    let mut sy: SpaceYaml = serde_yaml::from_str(&raw)?;
    sy.main_agent = new_main_id.clone();
    atomic_write(&space_yaml_path, serde_yaml::to_string(&sy)?.as_bytes())?;
    Ok(sy)
}

/// Update the space settings in `space.yaml`, preserving extra fields.
pub fn update_space_yaml(
    root: &Path,
    title: Option<&str>,
    default_model: Option<&str>,
    main_agent_id: Option<&AgentId>,
    network: Option<bool>,
) -> Result<SpaceYaml> {
    if let Some(new_main) = main_agent_id {
        let target_yaml = root
            .join("agents")
            .join(new_main.as_str())
            .join("agent.yaml");
        if !target_yaml.is_file() {
            bail!("cannot promote unknown agent '{new_main}' to main_agent");
        }
    }
    let space_yaml_path = root.join("space.yaml");
    let raw = std::fs::read_to_string(&space_yaml_path)?;
    let mut sy: SpaceYaml = serde_yaml::from_str(&raw)?;
    if let Some(t) = title
        && !t.trim().is_empty()
    {
        sy.title = t.trim().to_string();
    }
    if let Some(m) = default_model
        && !m.trim().is_empty()
    {
        sy.default_model = m.trim().to_string();
    }
    if let Some(new_main) = main_agent_id {
        sy.main_agent = new_main.clone();
    }
    if let Some(network) = network {
        sy.network = network;
    }
    atomic_write(&space_yaml_path, serde_yaml::to_string(&sy)?.as_bytes())?;
    Ok(sy)
}

/// Stage a complete new agent directory inside `.polvo-tmp/` then publish atomically to `agents/<id>`.
pub fn stage_and_publish_agent(
    root: &Path,
    local_space_id: &SpaceId,
    req: &CreateAgentRequest,
) -> Result<AgentDetail> {
    let clean_name = req.name.trim();
    if clean_name.is_empty() {
        bail!("agent name must not be empty");
    }

    let agents_dir = root.join("agents");
    std::fs::create_dir_all(&agents_dir)?;
    let candidate = allocate_agent_id(&agents_dir, clean_name, req.id.as_ref())?;
    let spec = build_new_agent_spec(root, req, clean_name, &candidate)?;
    publish_staged_agent(root, &agents_dir, &candidate, &spec)?;
    Ok(agent_detail_from_spec(local_space_id, candidate, spec))
}

struct NewAgentSpec {
    yaml: AgentYaml,
    yaml_bytes: Vec<u8>,
    soul_text: String,
    model: String,
    use_default_model: bool,
}

fn allocate_agent_id(
    agents_dir: &Path,
    clean_name: &str,
    requested_id: Option<&AgentId>,
) -> Result<AgentId> {
    let id = slugify_id(
        requested_id
            .map(|id| id.as_str().trim())
            .filter(|s| !s.is_empty())
            .unwrap_or(clean_name),
    );
    if id == "owner" {
        bail!(NAME_OF_THE_OWNER);
    }
    if agents_dir.join(&id).exists() {
        bail!("agent '{id}' already exists");
    }
    Ok(id.into())
}

fn build_new_agent_spec(
    root: &Path,
    req: &CreateAgentRequest,
    clean_name: &str,
    candidate: &AgentId,
) -> Result<NewAgentSpec> {
    let space_yaml: SpaceYaml =
        serde_yaml::from_str(&std::fs::read_to_string(root.join("space.yaml"))?)?;
    let use_default_model = req.model.as_deref().map(str::trim).unwrap_or("").is_empty();
    let model = if use_default_model {
        space_yaml.default_model.clone()
    } else {
        req.model
            .clone()
            .unwrap_or_else(|| space_yaml.default_model.clone())
    };
    let yaml = new_agent_yaml(req, clean_name, candidate, &model, use_default_model);
    let soul_text = first_nonempty(&[req.soul.as_deref(), req.personality.as_deref()])
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("# {clean_name}\n\nFocus on clear, well-tested work.\n"));
    let yaml_bytes = serde_yaml::to_string(&yaml)?.into_bytes();
    Ok(NewAgentSpec {
        yaml,
        yaml_bytes,
        soul_text,
        model,
        use_default_model,
    })
}

fn new_agent_yaml(
    req: &CreateAgentRequest,
    clean_name: &str,
    candidate: &AgentId,
    model: &str,
    use_default_model: bool,
) -> AgentYaml {
    let seed = req
        .character_seed
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let derived = seed.map(character_from_seed);
    AgentYaml {
        id: candidate.clone(),
        name: clean_name.to_string(),
        role: first_nonempty(&[req.role.as_deref(), req.purpose.as_deref()])
            .unwrap_or("Specialist")
            .to_string(),
        color: req
            .color
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(ToOwned::to_owned)
            .or_else(|| derived.as_ref().map(|(_, color)| color.clone()))
            .unwrap_or_else(|| "#ad9df8".to_string()),
        shape: req
            .shape
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .or_else(|| derived.as_ref().map(|(shape, _)| shape.clone())),
        avatar: None,
        model: model.to_string(),
        use_default_model,
        account_alias: None,
        harness: "crab".to_string(),
        fallbacks: Vec::new(),
        skills: clean_id_list(req.skills.as_deref()),
        projects: clean_id_list(req.projects.as_deref()),
        delegates: Vec::new(),
        credential_aliases: Vec::new(),
        extra: BTreeMap::new(),
    }
}

fn publish_staged_agent(
    root: &Path,
    agents_dir: &Path,
    candidate: &AgentId,
    spec: &NewAgentSpec,
) -> Result<()> {
    let tmp_root = root.join(".polvo-tmp");
    std::fs::create_dir_all(&tmp_root)?;
    let stage_dir = tmp_root.join(format!("agent-{}-{}", candidate, Uuid::new_v4().simple()));
    std::fs::create_dir_all(stage_dir.join("memory"))?;
    std::fs::write(stage_dir.join("agent.yaml"), &spec.yaml_bytes)?;
    std::fs::write(stage_dir.join("SOUL.md"), spec.soul_text.as_bytes())?;
    std::fs::write(stage_dir.join("MEMORY.md"), b"# Memory\n")?;
    std::fs::write(stage_dir.join("memory/.gitkeep"), b"")?;
    let dest = agents_dir.join(candidate.as_str());
    std::fs::rename(&stage_dir, &dest).with_context(|| {
        let _ = std::fs::remove_dir_all(&stage_dir);
        format!("failed to publish agent directory {}", dest.display())
    })?;
    Ok(())
}

fn agent_detail_from_spec(
    local_space_id: &SpaceId,
    candidate: AgentId,
    spec: NewAgentSpec,
) -> AgentDetail {
    AgentDetail {
        id: candidate,
        space_id: local_space_id.clone(),
        name: spec.yaml.name,
        role: spec.yaml.role,
        is_main: false,
        color: spec.yaml.color,
        shape: spec.yaml.shape,
        avatar: None,
        model: spec.model,
        use_default_model: spec.use_default_model,
        account_alias: None,
        harness: spec.yaml.harness,
        fallbacks: spec.yaml.fallbacks,
        skills: spec.yaml.skills,
        projects: spec.yaml.projects,
        delegates: Vec::new(),
        credential_aliases: Vec::new(),
        soul: spec.soul_text.clone(),
        soul_revision: sha256_hex(spec.soul_text.as_bytes()),
        yaml_revision: sha256_hex(&spec.yaml_bytes),
        profile_id: None,
    }
}

fn first_nonempty<'a>(values: &[Option<&'a str>]) -> Option<&'a str> {
    values
        .iter()
        .copied()
        .flatten()
        .map(str::trim)
        .find(|s| !s.is_empty())
}

fn clean_id_list(values: Option<&[String]>) -> Vec<String> {
    let mut out = Vec::new();
    let Some(values) = values else {
        return out;
    };
    for value in values {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            continue;
        }
        let id = slugify_id(trimmed);
        if !out.iter().any(|existing| existing == &id) {
            out.push(id);
        }
    }
    out
}

const CHARACTER_SHAPES: &[&str] = &[
    "ghost", "egg", "mug", "cloud", "bunny", "sprout", "bubble", "cat", "bear", "mushroom",
    "acorn", "star", "drop", "cactus", "heart", "crab",
];
const CHARACTER_COLORS: &[&str] = &[
    "#7d9b76", "#3d8b8b", "#6b7c93", "#ad9df8", "#b5838d", "#c97b84", "#c4846a", "#d4a373",
    "#c4a35a", "#6b8f71", "#c2b280", "#8d8a84",
];

fn character_from_seed(seed: &str) -> (String, String) {
    let digest = sha256_hex(seed.as_bytes());
    let shape_idx = usize::from_str_radix(&digest[..8], 16).unwrap_or(0) % CHARACTER_SHAPES.len();
    let color_idx = usize::from_str_radix(&digest[8..16], 16).unwrap_or(0) % CHARACTER_COLORS.len();
    (
        CHARACTER_SHAPES[shape_idx].to_string(),
        CHARACTER_COLORS[color_idx].to_string(),
    )
}

/// The first half of a delete, which is quick: without its `agent.yaml` the folder is no agent. The
/// caller removes the folder next. Returns the paths that change.
pub fn remove_agent_yaml(
    root: &Path,
    agent_id: &AgentId,
) -> std::result::Result<Vec<String>, SpaceFsError> {
    let space_yaml_path = root.join("space.yaml");
    let raw = std::fs::read_to_string(&space_yaml_path)?;
    let sy: SpaceYaml = serde_yaml::from_str(&raw)
        .map_err(|e| SpaceFsError::InvalidConfig(format!("invalid space.yaml: {e}")))?;

    if sy.main_agent == *agent_id {
        return Err(SpaceFsError::MainAgentProtected);
    }

    let agent_dir = root.join("agents").join(agent_id.as_str());
    if !agent_dir.is_dir() {
        return Err(SpaceFsError::NotFound);
    }

    // The lists go first: if one cannot be written, the agent is still there to delete again.
    let mut changed = Vec::new();
    replace_in_delegates(root, agent_id, None, &mut changed)?;
    match std::fs::remove_file(agent_dir.join("agent.yaml")) {
        // A delete that was cut short left the rest of the folder.
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err.into()),
        _ => {}
    }
    changed.push(format!("agents/{agent_id}"));
    Ok(changed)
}

/// The second half of a delete. The agent is gone already, so what cannot be removed stays, is
/// logged and does not stop the delete.
pub fn remove_agent_folder(root: &Path, agent_id: &AgentId) {
    let folder = root.join("agents").join(agent_id.as_str());
    if let Err(err) = std::fs::remove_dir_all(&folder)
        && err.kind() != std::io::ErrorKind::NotFound
    {
        let folder = folder.display();
        tracing::warn!(%folder, error = %err, "an agent's folder could not be removed");
    }
}

/// Puts another id in the place of an agent's id, or takes the id out.
pub(crate) fn replace_id(ids: &mut Vec<AgentId>, from: &AgentId, to: Option<&AgentId>) {
    if let Some(to) = to
        && !ids.contains(to)
        && let Some(id) = ids.iter_mut().find(|id| *id == from)
    {
        *id = to.clone();
    }
    ids.retain(|id| id != from);
}

/// [`replace_id`] in the `delegates` of every other agent. Returns the paths that changed.
pub(crate) fn replace_in_delegates(
    root: &Path,
    agent_id: &AgentId,
    to: Option<&AgentId>,
    changed: &mut Vec<String>,
) -> std::io::Result<()> {
    edit_every_agent(root, changed, |folder, agent| {
        if folder == agent_id.as_str() {
            return false;
        }
        // A copy of the folder, made by hand, still has the id of the agent that goes. The next
        // open would take it for that agent, renamed, and give it the chats.
        // An older version wrote the space in front, as in `space_1:ada`.
        let is_copy =
            to.is_none() && agent.id.as_str().rsplit(':').next() == Some(agent_id.as_str());
        if is_copy {
            agent.id = folder.into();
        } else if !agent.delegates.contains(agent_id) {
            return false;
        }
        replace_id(&mut agent.delegates, agent_id, to);
        true
    })
}

/// Takes the alias of a project off the list of every agent.
pub fn take_project_from_agents(
    root: &Path,
    alias: &str,
    changed: &mut Vec<String>,
) -> std::io::Result<()> {
    edit_every_agent(root, changed, |_, agent| {
        let before = agent.projects.len();
        agent.projects.retain(|project| project != alias);
        agent.projects.len() != before
    })
}

/// Saves the `agent.yaml` of each agent for which `edit` says that it changed something, and adds
/// its path to `changed`. `edit` also gets the name of the agent's folder.
fn edit_every_agent(
    root: &Path,
    changed: &mut Vec<String>,
    edit: impl Fn(&str, &mut AgentYaml) -> bool,
) -> std::io::Result<()> {
    for entry in std::fs::read_dir(root.join("agents"))? {
        let entry = entry?;
        // A link could lead to a folder outside the space.
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let yaml_path = entry.path().join("agent.yaml");
        // A file that is missing or invalid already has its own warning.
        let Some(mut agent) = std::fs::read_to_string(&yaml_path)
            .ok()
            .and_then(|raw| serde_yaml::from_str::<AgentYaml>(&raw).ok())
        else {
            continue;
        };
        let folder = entry.file_name().to_string_lossy().into_owned();
        if !edit(&folder, &mut agent) {
            continue;
        }
        let yaml = serde_yaml::to_string(&agent).map_err(std::io::Error::other)?;
        atomic_write(&yaml_path, yaml.as_bytes())?;
        changed.push(format!("agents/{folder}/agent.yaml"));
    }
    Ok(())
}

/// Removes the file in `projects/` that describes a project, and returns its path in the space.
/// It is found by the ID inside, so the ID never becomes part of a path.
pub fn delete_project_yaml(root: &Path, project_id: &str) -> Result<Option<String>> {
    let dir = root.join("projects");
    // An agent could put a link here that leads to a folder outside the space.
    if !dir.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        return Ok(None);
    }
    for entry in std::fs::read_dir(&dir)? {
        let path = entry?.path();
        let is_yaml = path
            .extension()
            .is_some_and(|ext| ext == "yaml" || ext == "yml");
        let describes_it = is_yaml
            && std::fs::read_to_string(&path)
                .ok()
                .and_then(|text| serde_yaml::from_str::<ProjectYaml>(&text).ok())
                .is_some_and(|project| project.id == project_id);
        if describes_it {
            std::fs::remove_file(&path)?;
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            return Ok(Some(format!("projects/{name}")));
        }
    }
    Ok(None)
}

/// Write a portable `projects/<id>.yaml` (never contains local host paths).
pub fn write_project_yaml(root: &Path, project: &ProjectYaml) -> Result<()> {
    let path = root.join("projects").join(format!("{}.yaml", project.id));
    atomic_write(&path, serde_yaml::to_string(project)?.as_bytes())?;
    Ok(())
}
