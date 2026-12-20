use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use super::models::{
    AgentYaml, DEFAULT_SPACE_MODEL, LoadedSpace, ProjectYaml, SPACE_SCHEMA_VERSION, SpaceYaml,
    atomic_write, normalize_harness, sha256_hex,
};
use crate::types::{AgentDetail, DiagnosticItem, SpaceId};

/// Load and validate a space directory, repairing missing `main_agent` deterministically
/// without overwriting user files, and collecting diagnostics without blocking browsing.
pub fn load_and_validate_space(root: &Path, local_space_id: &SpaceId) -> Result<LoadedSpace> {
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
                main_agent: "polvo".into(),
                default_model: DEFAULT_SPACE_MODEL.to_string(),
                // The unreadable file may say `network: false`.
                network: false,
                extra: BTreeMap::new(),
            }
        }
    };

    let readable = diagnostics.is_empty();

    if space_yaml.version != SPACE_SCHEMA_VERSION {
        diagnostics.push(DiagnosticItem {
            file: "space.yaml".to_string(),
            field: Some("version".to_string()),
            severity: "warning".to_string(),
            message: format!(
                "Unsupported space.yaml version {} (expected {})",
                space_yaml.version, SPACE_SCHEMA_VERSION
            ),
            fix: Some(format!(
                "Set version: {SPACE_SCHEMA_VERSION} in space.yaml."
            )),
        });
    }

    // Load agents/*/agent.yaml + SOUL.md
    let mut agents = Vec::new();
    let agents_dir = root.join("agents");
    if agents_dir.is_dir() {
        let mut dir_names: Vec<String> = Vec::new();
        for entry in std::fs::read_dir(&agents_dir)? {
            let entry = entry?;
            if entry.file_type()?.is_dir()
                && let Some(name) = entry.file_name().to_str()
                && !name.starts_with('.')
            {
                dir_names.push(name.to_string());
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

            if agent_yaml.id.as_str().trim().is_empty() {
                diagnostics.push(DiagnosticItem {
                    file: format!("agents/{dir_name}/agent.yaml"),
                    field: Some("id".to_string()),
                    severity: "error".to_string(),
                    message: "Agent id must not be empty".to_string(),
                    fix: Some(format!(
                        "Set id: {dir_name} in agents/{dir_name}/agent.yaml."
                    )),
                });
                continue;
            }

            let soul_path = agent_dir.join("SOUL.md");
            let (soul, soul_rev) = if soul_path.is_file() {
                let b = std::fs::read(&soul_path)?;
                (String::from_utf8_lossy(&b).to_string(), sha256_hex(&b))
            } else {
                (String::new(), sha256_hex(b""))
            };

            agents.push(AgentDetail {
                id: agent_yaml.id.clone(),
                space_id: local_space_id.clone(),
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
                harness: normalize_harness(&agent_yaml.harness),
                fallbacks: agent_yaml.fallbacks,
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
        let repaired_id = if agents.iter().any(|a| a.id.as_str() == "polvo") {
            "polvo".into()
        } else if let Some(first) = agents.first() {
            first.id.clone()
        } else {
            // Seed Polvo without overwriting any existing files
            let polvo_dir = root.join("agents/polvo");
            std::fs::create_dir_all(polvo_dir.join("memory"))?;
            let polvo_yaml = AgentYaml {
                id: "polvo".into(),
                name: "Polvo".to_string(),
                role: "Orchestrator".to_string(),
                color: "#48cae4".to_string(),
                shape: Some("octopus".to_string()),
                avatar: None,
                model: space_yaml.default_model.clone(),
                use_default_model: true,
                account_alias: None,
                harness: "crab".to_string(),
                fallbacks: Vec::new(),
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
                id: "polvo".into(),
                space_id: local_space_id.clone(),
                name: "Polvo".to_string(),
                role: "Orchestrator".to_string(),
                is_main: true,
                color: "#48cae4".to_string(),
                shape: Some("octopus".to_string()),
                avatar: None,
                model: space_yaml.default_model.clone(),
                use_default_model: true,
                account_alias: None,
                harness: "crab".to_string(),
                fallbacks: Vec::new(),
                skills: Vec::new(),
                projects: Vec::new(),
                delegates: Vec::new(),
                credential_aliases: Vec::new(),
                soul: String::from_utf8_lossy(&soul_bytes).to_string(),
                soul_revision: sha256_hex(&soul_bytes),
                yaml_revision: sha256_hex(&yaml_bytes),
                profile_id: None,
            });
            "polvo".into()
        };

        let old = space_yaml.main_agent.clone();
        space_yaml.main_agent = repaired_id.clone();
        // A file that cannot be read stays as it is, for its owner to fix.
        if readable {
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
    }

    // Mark main agent and sort so main agent is always first, rest alphabetical by id
    for a in &mut agents {
        a.is_main = a.id == space_yaml.main_agent;
    }
    agents.sort_by(|a, b| b.is_main.cmp(&a.is_main).then_with(|| a.id.cmp(&b.id)));

    // Validate agent delegation references
    let agent_ids: std::collections::HashSet<_> = agents.iter().map(|a| &a.id).collect();
    for a in &agents {
        for target in &a.delegates {
            if !agent_ids.contains(target) {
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
                && matches!(
                    path.extension().and_then(|e| e.to_str()),
                    Some("yaml" | "yml")
                )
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
