use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::spaces::fs::SpaceFsError;
use crate::spaces::git::{checkpoint_space, git_run};
use crate::types::{AgentDetail, CreateAgentRequest, DiagnosticItem};

pub const SPACE_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_SPACE_MODEL: &str = "subq-savant-latest";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SpaceYaml {
    pub version: u32,
    pub id: String,
    pub title: String,
    pub main_agent: String,
    #[serde(default = "default_model")]
    pub default_model: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

fn default_model() -> String {
    DEFAULT_SPACE_MODEL.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AgentYaml {
    pub id: String,
    pub name: String,
    #[serde(default = "default_role")]
    pub role: String,
    #[serde(default = "default_color")]
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    #[serde(default = "default_model")]
    pub model: String,
    #[serde(default = "default_true")]
    pub use_default_model: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_alias: Option<String>,
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub projects: Vec<String>,
    #[serde(default)]
    pub delegates: Vec<String>,
    #[serde(default)]
    pub credential_aliases: Vec<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

fn default_role() -> String {
    "Specialist".to_string()
}

fn default_color() -> String {
    "#48cae4".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProjectYaml {
    pub id: String,
    pub alias: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_url: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone)]
pub struct BootstrapResult {
    pub space_yaml: SpaceYaml,
    pub initial_commit: String,
}

#[derive(Debug, Clone)]
pub struct LoadedSpace {
    pub space_yaml: SpaceYaml,
    pub agents: Vec<AgentDetail>,
    pub projects: Vec<ProjectYaml>,
    pub repairs: Vec<String>,
    pub diagnostics: Vec<DiagnosticItem>,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

pub fn slugify_id(input: &str) -> String {
    let mut out = String::new();
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if (ch == '-' || ch == '_' || ch == ' ') && !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        format!("item-{}", &Uuid::new_v4().simple().to_string()[..6])
    } else {
        trimmed
    }
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let tmp_name = format!(".{file_name}.{}.tmp", Uuid::new_v4().simple());
    let tmp_path = path.with_file_name(tmp_name);
    std::fs::write(&tmp_path, bytes)?;
    std::fs::rename(&tmp_path, path)?;
    Ok(())
}

/// Bootstrap a new Git-backed Polvo space in a new or empty directory.
/// Rejects unrelated non-empty directories without modifying them.
pub fn bootstrap_space(root: &Path, title: &str) -> Result<BootstrapResult> {
    if root.exists() {
        if !root.is_dir() {
            bail!("target path is not a directory: {}", root.display());
        }
        let mut entries = std::fs::read_dir(root)?;
        if entries.next().is_some() {
            bail!(
                "refusing to bootstrap space in non-empty directory {}",
                root.display()
            );
        }
    } else {
        std::fs::create_dir_all(root)
            .with_context(|| format!("failed to create space dir {}", root.display()))?;
    }

    let clean_title = if title.trim().is_empty() {
        root.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("New Space")
            .to_string()
    } else {
        title.trim().to_string()
    };

    let space_yaml = SpaceYaml {
        version: SPACE_SCHEMA_VERSION,
        id: format!("sp_{}", Uuid::new_v4().simple()),
        title: clean_title.clone(),
        main_agent: "polvo".to_string(),
        default_model: DEFAULT_SPACE_MODEL.to_string(),
        extra: BTreeMap::new(),
    };

    let polvo_yaml = AgentYaml {
        id: "polvo".to_string(),
        name: "Polvo".to_string(),
        role: "Orchestrator".to_string(),
        color: "#48cae4".to_string(),
        shape: Some("octopus".to_string()),
        avatar: None,
        model: DEFAULT_SPACE_MODEL.to_string(),
        use_default_model: true,
        account_alias: None,
        skills: vec!["starter".to_string()],
        projects: Vec::new(),
        delegates: Vec::new(),
        credential_aliases: Vec::new(),
        extra: BTreeMap::new(),
    };

    // Write canonical layout
    atomic_write(
        &root.join("space.yaml"),
        serde_yaml::to_string(&space_yaml)?.as_bytes(),
    )?;
    atomic_write(
        &root.join("agents/polvo/agent.yaml"),
        serde_yaml::to_string(&polvo_yaml)?.as_bytes(),
    )?;
    atomic_write(
        &root.join("agents/polvo/SOUL.md"),
        format!(
            "# Polvo\n\nCoordinate work in {clean_title}. Clarify goals, confirm plans before dispatching, and keep durable decisions in the shared wiki.\n"
        )
        .as_bytes(),
    )?;
    atomic_write(
        &root.join("agents/polvo/MEMORY.md"),
        b"# Memory\n\nDurable working conventions and personal notes.\n",
    )?;
    atomic_write(&root.join("agents/polvo/memory/.gitkeep"), b"")?;
    atomic_write(
        &root.join("skills/starter/SKILL.md"),
        b"---\nname: Starter\ndescription: Clear, verifiable engineering and documentation habits.\n---\n\n# Starter Skill\n\nVerify assumptions against real files, keep changes minimal, and document decisions in `wiki/`.\n",
    )?;
    atomic_write(
        &root.join("wiki/index.md"),
        format!(
            "# {clean_title} Wiki\n\nShared knowledge, decisions, and architecture notes for this space.\n"
        )
        .as_bytes(),
    )?;
    std::fs::create_dir_all(root.join("projects"))?;
    atomic_write(&root.join("projects/.gitkeep"), b"")?;
    atomic_write(
        &root.join(".gitignore"),
        b".polvo-tmp/\n*.tmp\n.DS_Store\n",
    )?;

    // Initialize distinct Git repository with local fallback identity (offline, no global git config)
    git_run(root, &["init", "-b", "main"]).or_else(|_| git_run(root, &["init"]))?;
    let commit_sha = checkpoint_space(root, "polvo", "Initial space bootstrap", None)?
        .context("expected initial bootstrap commit")?;

    Ok(BootstrapResult {
        space_yaml,
        initial_commit: commit_sha,
    })
}

/// Load and validate a space directory, repairing missing `main_agent` deterministically
/// without overwriting user files, and collecting diagnostics without blocking browsing.
pub fn load_and_validate_space(root: &Path, local_space_id: &str) -> Result<LoadedSpace> {
    let mut repairs = Vec::new();
    let mut diagnostics = Vec::new();

    let space_yaml_path = root.join("space.yaml");
    if !space_yaml_path.is_file() {
        bail!("not a Polvo space (missing space.yaml): {}", root.display());
    }

    let raw_space = std::fs::read_to_string(&space_yaml_path)
        .with_context(|| format!("failed to read {}", space_yaml_path.display()))?;
    let mut space_yaml: SpaceYaml = match serde_yaml::from_str(&raw_space) {
        Ok(sy) => sy,
        Err(err) => {
            diagnostics.push(DiagnosticItem {
                file: "space.yaml".to_string(),
                field: None,
                severity: "error".to_string(),
                message: format!("Invalid YAML in space.yaml: {err}"),
                fix: Some("Fix the YAML syntax in space.yaml and reload.".to_string()),
            });
            SpaceYaml {
                version: SPACE_SCHEMA_VERSION,
                id: format!("sp_invalid_{}", &sha256_hex(raw_space.as_bytes())[..8]),
                title: root
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Space")
                    .to_string(),
                main_agent: "polvo".to_string(),
                default_model: DEFAULT_SPACE_MODEL.to_string(),
                extra: BTreeMap::new(),
            }
        }
    };

    if space_yaml.version != SPACE_SCHEMA_VERSION {
        diagnostics.push(DiagnosticItem {
            file: "space.yaml".to_string(),
            field: Some("version".to_string()),
            severity: "warning".to_string(),
            message: format!(
                "Unsupported space.yaml version {} (expected {})",
                space_yaml.version, SPACE_SCHEMA_VERSION
            ),
            fix: Some(format!("Set version: {SPACE_SCHEMA_VERSION} in space.yaml.")),
        });
    }

    // Load agents/*/agent.yaml + SOUL.md
    let mut agents = Vec::new();
    let agents_dir = root.join("agents");
    if agents_dir.is_dir() {
        let mut dir_names: Vec<String> = Vec::new();
        for entry in std::fs::read_dir(&agents_dir)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                if let Some(name) = entry.file_name().to_str() {
                    if !name.starts_with('.') {
                        dir_names.push(name.to_string());
                    }
                }
            }
        }
        dir_names.sort();

        for dir_name in dir_names {
            let agent_dir = agents_dir.join(&dir_name);
            let yaml_path = agent_dir.join("agent.yaml");
            if !yaml_path.is_file() {
                diagnostics.push(DiagnosticItem {
                    file: format!("agents/{dir_name}/agent.yaml"),
                    field: None,
                    severity: "error".to_string(),
                    message: format!("Missing agent.yaml for agent directory '{dir_name}'"),
                    fix: Some(format!("Restore or create agents/{dir_name}/agent.yaml.")),
                });
                continue;
            }
            let yaml_bytes = std::fs::read(&yaml_path)?;
            let yaml_rev = sha256_hex(&yaml_bytes);
            let agent_yaml: AgentYaml = match serde_yaml::from_slice(&yaml_bytes) {
                Ok(ay) => ay,
                Err(err) => {
                    diagnostics.push(DiagnosticItem {
                        file: format!("agents/{dir_name}/agent.yaml"),
                        field: None,
                        severity: "error".to_string(),
                        message: format!("Invalid YAML in agents/{dir_name}/agent.yaml: {err}"),
                        fix: Some(format!(
                            "Fix the YAML syntax in agents/{dir_name}/agent.yaml."
                        )),
                    });
                    continue;
                }
            };

            if agent_yaml.id.trim().is_empty() {
                diagnostics.push(DiagnosticItem {
                    file: format!("agents/{dir_name}/agent.yaml"),
                    field: Some("id".to_string()),
                    severity: "error".to_string(),
                    message: "Agent id must not be empty".to_string(),
                    fix: Some(format!("Set id: {dir_name} in agents/{dir_name}/agent.yaml.")),
                });
                continue;
            }

            let soul_path = agent_dir.join("SOUL.md");
            let (soul, soul_rev) = if soul_path.is_file() {
                let b = std::fs::read(&soul_path)?;
                (
                    String::from_utf8_lossy(&b).to_string(),
                    sha256_hex(&b),
                )
            } else {
                (String::new(), sha256_hex(b""))
            };

            agents.push(AgentDetail {
                id: agent_yaml.id.clone(),
                space_id: local_space_id.to_string(),
                name: agent_yaml.name,
                role: agent_yaml.role,
                is_main: false, // set after main_agent validation/repair
                color: agent_yaml.color,
                shape: agent_yaml.shape,
                avatar: agent_yaml.avatar,
                model: if agent_yaml.use_default_model {
                    space_yaml.default_model.clone()
                } else {
                    agent_yaml.model
                },
                use_default_model: agent_yaml.use_default_model,
                account_alias: agent_yaml.account_alias,
                skills: agent_yaml.skills,
                projects: agent_yaml.projects,
                delegates: agent_yaml.delegates,
                credential_aliases: agent_yaml.credential_aliases,
                soul,
                soul_revision: soul_rev,
                yaml_revision: yaml_rev,
                profile_id: None,
            });
        }
    }

    // Deterministic main_agent repair if missing or dangling
    let has_valid_main = agents.iter().any(|a| a.id == space_yaml.main_agent);
    if !has_valid_main {
        let repaired_id = if agents.iter().any(|a| a.id == "polvo") {
            "polvo".to_string()
        } else if let Some(first) = agents.first() {
            first.id.clone()
        } else {
            // Seed Polvo without overwriting any existing files
            let polvo_dir = root.join("agents/polvo");
            std::fs::create_dir_all(polvo_dir.join("memory"))?;
            let polvo_yaml = AgentYaml {
                id: "polvo".to_string(),
                name: "Polvo".to_string(),
                role: "Orchestrator".to_string(),
                color: "#48cae4".to_string(),
                shape: Some("octopus".to_string()),
                avatar: None,
                model: space_yaml.default_model.clone(),
                use_default_model: true,
                account_alias: None,
                skills: Vec::new(),
                projects: Vec::new(),
                delegates: Vec::new(),
                credential_aliases: Vec::new(),
                extra: BTreeMap::new(),
            };
            let yaml_bytes = serde_yaml::to_string(&polvo_yaml)?.into_bytes();
            if !polvo_dir.join("agent.yaml").exists() {
                atomic_write(&polvo_dir.join("agent.yaml"), &yaml_bytes)?;
            }
            if !polvo_dir.join("SOUL.md").exists() {
                atomic_write(&polvo_dir.join("SOUL.md"), b"# Polvo\n")?;
            }
            if !polvo_dir.join("MEMORY.md").exists() {
                atomic_write(&polvo_dir.join("MEMORY.md"), b"# Memory\n")?;
            }
            let soul_bytes = std::fs::read(polvo_dir.join("SOUL.md")).unwrap_or_default();
            agents.push(AgentDetail {
                id: "polvo".to_string(),
                space_id: local_space_id.to_string(),
                name: "Polvo".to_string(),
                role: "Orchestrator".to_string(),
                is_main: true,
                color: "#48cae4".to_string(),
                shape: Some("octopus".to_string()),
                avatar: None,
                model: space_yaml.default_model.clone(),
                use_default_model: true,
                account_alias: None,
                skills: Vec::new(),
                projects: Vec::new(),
                delegates: Vec::new(),
                credential_aliases: Vec::new(),
                soul: String::from_utf8_lossy(&soul_bytes).to_string(),
                soul_revision: sha256_hex(&soul_bytes),
                yaml_revision: sha256_hex(&yaml_bytes),
                profile_id: None,
            });
            "polvo".to_string()
        };

        let old = space_yaml.main_agent.clone();
        space_yaml.main_agent = repaired_id.clone();
        if let Ok(serialized) = serde_yaml::to_string(&space_yaml) {
            let _ = atomic_write(&space_yaml_path, serialized.as_bytes());
        }
        let msg = format!(
            "Repaired missing main_agent reference ('{old}' -> '{repaired_id}') in space.yaml"
        );
        repairs.push(msg.clone());
        diagnostics.push(DiagnosticItem {
            file: "space.yaml".to_string(),
            field: Some("main_agent".to_string()),
            severity: "repaired".to_string(),
            message: msg,
            fix: None,
        });
    }

    // Mark main agent and sort so main agent is always first, rest alphabetical by id
    for a in &mut agents {
        a.is_main = a.id == space_yaml.main_agent;
    }
    agents.sort_by(|a, b| b.is_main.cmp(&a.is_main).then_with(|| a.id.cmp(&b.id)));

    // Validate agent delegation references
    let agent_ids: std::collections::HashSet<&str> = agents.iter().map(|a| a.id.as_str()).collect();
    for a in &agents {
        for target in &a.delegates {
            if !agent_ids.contains(target.as_str()) {
                diagnostics.push(DiagnosticItem {
                    file: format!("agents/{}/agent.yaml", a.id),
                    field: Some("delegates".to_string()),
                    severity: "warning".to_string(),
                    message: format!("Delegation target '{target}' does not exist in this space"),
                    fix: Some(format!(
                        "Remove '{target}' from agents/{}/agent.yaml or create that agent.",
                        a.id
                    )),
                });
            }
        }
    }

    // Load projects/*.yaml
    let mut projects = Vec::new();
    let projects_dir = root.join("projects");
    if projects_dir.is_dir() {
        let mut yaml_files: Vec<PathBuf> = Vec::new();
        for entry in std::fs::read_dir(&projects_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file()
                && matches!(path.extension().and_then(|e| e.to_str()), Some("yaml" | "yml"))
            {
                yaml_files.push(path);
            }
        }
        yaml_files.sort();
        for path in yaml_files {
            let fname = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("project.yaml");
            match std::fs::read_to_string(&path)
                .ok()
                .and_then(|s| serde_yaml::from_str::<ProjectYaml>(&s).ok())
            {
                Some(py) => projects.push(py),
                None => diagnostics.push(DiagnosticItem {
                    file: format!("projects/{fname}"),
                    field: None,
                    severity: "error".to_string(),
                    message: format!("Invalid YAML in projects/{fname}"),
                    fix: Some(format!("Fix the YAML syntax in projects/{fname}.")),
                }),
            }
        }
    }

    Ok(LoadedSpace {
        space_yaml,
        agents,
        projects,
        repairs,
        diagnostics,
    })
}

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
