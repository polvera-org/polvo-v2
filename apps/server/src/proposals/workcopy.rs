use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::spaces::schema::sha256_hex;

use super::classify::{DestinationKind, classify_agent_destination, reject_symlink};
use super::create::{ProposeFileInput, ProposeIdentityRequest, create_identity_proposal_ex};
use super::memory::{MemoryWriteOutcome, write_memory_checked};
use crate::storage::Storage;

#[derive(Debug, Clone)]
pub struct WorkingCopy {
    pub root: PathBuf,
    pub agent_id: String,
    pub base_revisions: HashMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub struct ReconcileReport {
    pub saved: Vec<String>,
    pub proposed: Vec<String>,
    pub not_saved: Vec<String>,
}

pub fn stage_working_copy(
    space_root: &Path,
    agent_id: &str,
    dest_root: &Path,
) -> Result<WorkingCopy> {
    let src = space_root.join("agents").join(agent_id);
    std::fs::create_dir_all(dest_root)
        .with_context(|| format!("failed to create working copy {}", dest_root.display()))?;
    let mut base_revisions = HashMap::new();
    copy_agent_tree(&src, dest_root, agent_id, "", &mut base_revisions)?;
    Ok(WorkingCopy {
        root: dest_root.to_path_buf(),
        agent_id: agent_id.to_string(),
        base_revisions,
    })
}

pub fn reconcile_working_copy(
    storage: &Storage,
    space_id: &str,
    space_root: &Path,
    copy: &WorkingCopy,
    thread_id: Option<&str>,
    run_id: Option<&str>,
) -> Result<ReconcileReport> {
    let mut report = ReconcileReport::default();
    let mut identity_files = Vec::new();
    walk_copy(&copy.root, &copy.root, &mut |agent_rel, abs| {
        if let Err(e) = reject_symlink(abs) {
            report.not_saved.push(e.message);
            return;
        }
        let Ok(bytes) = std::fs::read(abs) else {
            return;
        };
        let rev = sha256_hex(&bytes);
        if copy.base_revisions.get(agent_rel).map(String::as_str) == Some(rev.as_str()) {
            return;
        }
        let Ok(dest) = classify_agent_destination(&copy.agent_id, agent_rel) else {
            report.not_saved.push(format!(
                "rejected unsupported working-copy path {agent_rel}"
            ));
            return;
        };
        let text = String::from_utf8_lossy(&bytes).to_string();
        match dest.kind {
            DestinationKind::Memory => {
                let expected = copy.base_revisions.get(agent_rel).map(String::as_str);
                match write_memory_checked(
                    space_id,
                    space_root,
                    &copy.agent_id,
                    agent_rel,
                    &text,
                    expected,
                ) {
                    MemoryWriteOutcome::Saved { path, .. } => report.saved.push(path),
                    MemoryWriteOutcome::NotSaved { reason, .. } => report.not_saved.push(reason),
                }
            }
            DestinationKind::Identity => identity_files.push(ProposeFileInput {
                path: agent_rel.to_string(),
                content: text,
            }),
        }
    })?;
    if !identity_files.is_empty() {
        match create_identity_proposal_ex(&ProposeIdentityRequest {
            storage,
            space_id,
            space_root,
            agent_id: &copy.agent_id,
            thread_id,
            run_id,
            reason: "Working-copy identity edit",
            files: &identity_files,
        }) {
            Ok((p, created)) => {
                if created {
                    report.proposed.push(p.id);
                }
            }
            Err(e) => report.not_saved.push(e.to_string()),
        }
    }
    Ok(report)
}

fn copy_agent_tree(
    src_dir: &Path,
    dest_dir: &Path,
    agent_id: &str,
    rel: &str,
    bases: &mut HashMap<String, String>,
) -> Result<()> {
    if !src_dir.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(src_dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let child_rel = if rel.is_empty() {
            name.to_string()
        } else {
            format!("{rel}/{name}")
        };
        let src = entry.path();
        let dest = dest_dir.join(name);
        let meta = std::fs::symlink_metadata(&src)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            std::fs::create_dir_all(&dest)?;
            copy_agent_tree(&src, &dest, agent_id, &child_rel, bases)?;
        } else if meta.is_file() && classify_agent_destination(agent_id, &child_rel).is_ok() {
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&src, &dest)?;
            bases.insert(child_rel, sha256_hex(&std::fs::read(&src)?));
        }
    }
    Ok(())
}

fn walk_copy(root: &Path, dir: &Path, visit: &mut dyn FnMut(&str, &Path)) -> Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let meta = std::fs::symlink_metadata(&path)?;
        if meta.is_dir() {
            walk_copy(root, &path, visit)?;
        } else {
            visit(&rel, &path);
        }
    }
    Ok(())
}
