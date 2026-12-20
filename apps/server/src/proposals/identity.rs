use std::path::Path;

use crate::types::AgentId;
use anyhow::{Result, bail};

const MAX_PROPOSAL_BYTES: usize = 2 * 1024 * 1024;

/// The name inside the agent folder of an identity file: `SOUL.md` or `agent.yaml`.
/// `path` is that name or `agents/<agent_id>/<name>`.
pub fn identity_file(agent_id: &AgentId, path: &str) -> Result<&'static str> {
    match path
        .strip_prefix(&format!("agents/{agent_id}/"))
        .unwrap_or(path)
    {
        "SOUL.md" => Ok("SOUL.md"),
        "agent.yaml" => Ok("agent.yaml"),
        _ => bail!("'{path}' is not an identity file (SOUL.md or agent.yaml)"),
    }
}

pub fn reject_unsafe_bytes(bytes: &[u8]) -> Result<()> {
    if bytes.len() > MAX_PROPOSAL_BYTES {
        bail!("File exceeds {MAX_PROPOSAL_BYTES} byte limit");
    }
    if bytes.contains(&0) {
        bail!("Binary content is not supported for memory or identity files");
    }
    Ok(())
}

pub fn reject_symlink(path: &Path) -> Result<()> {
    if std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()) {
        bail!("Symlinks are not allowed: {}", path.display());
    }
    Ok(())
}
