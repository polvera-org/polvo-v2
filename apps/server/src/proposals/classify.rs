use std::path::{Component, Path};

const MAX_PROPOSAL_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DestinationKind {
    Memory,
    Identity,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassifiedDestination {
    pub kind: DestinationKind,
    /// Path relative to the space root, e.g. `agents/polvo/SOUL.md`.
    pub space_rel: String,
    /// Path relative to the agent directory, e.g. `SOUL.md`.
    pub agent_rel: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassifyError {
    pub code: &'static str,
    pub message: String,
}

impl ClassifyError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// Normalize and classify a write aimed at the calling agent's own directory.
pub fn classify_agent_destination(
    agent_id: &str,
    raw_path: &str,
) -> Result<ClassifiedDestination, ClassifyError> {
    let trimmed = raw_path.trim().trim_start_matches('/');
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err(ClassifyError::new(
            "invalid_path",
            "Path is empty or contains NUL",
        ));
    }
    let stripped = strip_agent_prefix(agent_id, trimmed);
    let clean = normalize_rel(stripped)?;
    reject_unsupported(&clean)?;
    let agent_rel = clean.replace('\\', "/");
    let space_rel = format!("agents/{agent_id}/{agent_rel}");
    let kind = if is_memory_path(&agent_rel) {
        DestinationKind::Memory
    } else if is_identity_path(&agent_rel) {
        DestinationKind::Identity
    } else {
        return Err(ClassifyError::new(
            "unsupported_file",
            format!("'{agent_rel}' is not a supported memory or identity destination"),
        ));
    };
    Ok(ClassifiedDestination {
        kind,
        space_rel,
        agent_rel,
    })
}

pub fn reject_unsafe_bytes(bytes: &[u8]) -> Result<(), ClassifyError> {
    if bytes.len() > MAX_PROPOSAL_BYTES {
        return Err(ClassifyError::new(
            "oversized_file",
            format!("File exceeds {MAX_PROPOSAL_BYTES} byte limit"),
        ));
    }
    if bytes.contains(&0) {
        return Err(ClassifyError::new(
            "unsupported_file",
            "Binary content is not supported for memory or identity files",
        ));
    }
    Ok(())
}

pub fn reject_symlink(path: &Path) -> Result<(), ClassifyError> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(ClassifyError::new(
            "symlink_rejected",
            format!("Symlinks are not allowed: {}", path.display()),
        )),
        _ => Ok(()),
    }
}

fn strip_agent_prefix<'a>(agent_id: &str, path: &'a str) -> &'a str {
    let unix = path.replace('\\', "/");
    // Keep original slice if no rewrite needed; unix is owned so re-match on path.
    let _ = unix;
    if let Some(rest) = path.strip_prefix(&format!("agents/{agent_id}/")) {
        return rest;
    }
    if let Some(rest) = path.strip_prefix(&format!("{agent_id}/")) {
        return rest;
    }
    if let Some(rest) = path.strip_prefix("/workspace/self/") {
        return rest;
    }
    path
}

fn normalize_rel(rel: &str) -> Result<String, ClassifyError> {
    let p = Path::new(rel);
    if p.is_absolute() {
        return Err(ClassifyError::new(
            "path_traversal",
            "Absolute paths are rejected",
        ));
    }
    let mut parts = Vec::new();
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg
                    .to_str()
                    .ok_or_else(|| ClassifyError::new("invalid_path", "Path is not valid UTF-8"))?;
                if s == ".git" || s == ".polvo-tmp" {
                    return Err(ClassifyError::new("invalid_path", "Reserved path segment"));
                }
                parts.push(s.to_string());
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(ClassifyError::new(
                    "path_traversal",
                    "Path traversal is rejected",
                ));
            }
        }
    }
    if parts.is_empty() {
        return Err(ClassifyError::new("invalid_path", "Path is empty"));
    }
    Ok(parts.join("/"))
}

fn is_memory_path(agent_rel: &str) -> bool {
    if agent_rel == "MEMORY.md" {
        return true;
    }
    if let Some(rest) = agent_rel.strip_prefix("memory/") {
        return !rest.is_empty() && !rest.contains('/') && rest.ends_with(".md") && rest != ".md";
    }
    false
}

fn is_identity_path(agent_rel: &str) -> bool {
    matches!(agent_rel, "SOUL.md" | "agent.yaml")
}

fn reject_unsupported(agent_rel: &str) -> Result<(), ClassifyError> {
    if agent_rel.ends_with(".yaml") || agent_rel.ends_with(".yml") || agent_rel.ends_with(".md") {
        return Ok(());
    }
    Err(ClassifyError::new(
        "unsupported_file",
        format!("Unsupported file type for '{agent_rel}'"),
    ))
}
