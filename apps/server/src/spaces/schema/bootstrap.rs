use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, bail};
use uuid::Uuid;

use super::models::{
    AgentYaml, BootstrapResult, DEFAULT_SPACE_MODEL, SPACE_SCHEMA_VERSION, SpaceYaml, atomic_write,
};
use crate::spaces::git::{checkpoint_space, git_run};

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
        main_agent: "polvo".into(),
        default_model: DEFAULT_SPACE_MODEL.to_string(),
        network: true,
        extra: BTreeMap::new(),
    };

    let polvo_yaml = AgentYaml {
        id: "polvo".into(),
        name: "Polvo".to_string(),
        role: "Orchestrator".to_string(),
        color: "#48cae4".to_string(),
        shape: Some("octopus".to_string()),
        avatar: None,
        model: DEFAULT_SPACE_MODEL.to_string(),
        use_default_model: true,
        account_alias: None,
        harness: "crab".to_string(),
        fallbacks: Vec::new(),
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
    atomic_write(&root.join(".gitignore"), b".polvo-tmp/\n*.tmp\n.DS_Store\n")?;

    // Initialize distinct Git repository with local fallback identity (offline, no global git config)
    git_run(root, &["init", "-b", "main"]).or_else(|_| git_run(root, &["init"]))?;
    let commit_sha = checkpoint_space(root, "polvo", "Initial space bootstrap", None)?
        .context("expected initial bootstrap commit")?;

    Ok(BootstrapResult {
        space_yaml,
        initial_commit: commit_sha,
    })
}
