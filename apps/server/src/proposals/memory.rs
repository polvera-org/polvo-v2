use std::collections::HashMap;
use std::path::Path;

use crate::spaces::fs::{SpaceFsError, save_file};
use crate::spaces::git::checkpoint_space;
use crate::spaces::lock::lock_agent_files;
use crate::spaces::schema::sha256_hex;

use super::classify::{
    DestinationKind, classify_agent_destination, reject_symlink, reject_unsafe_bytes,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemoryWriteOutcome {
    Saved {
        path: String,
        revision: String,
        merged: bool,
    },
    NotSaved {
        reason: String,
        conflict_note: Option<String>,
    },
}

pub fn write_memory_checked(
    space_id: &str,
    space_root: &Path,
    agent_id: &str,
    raw_path: &str,
    content: &str,
    expected_revision: Option<&str>,
) -> MemoryWriteOutcome {
    let dest = match classify_agent_destination(agent_id, raw_path) {
        Ok(d) if d.kind == DestinationKind::Memory => d,
        Ok(_) => {
            return MemoryWriteOutcome::NotSaved {
                reason: "Identity files cannot be written as memory; propose the change instead."
                    .to_string(),
                conflict_note: None,
            };
        }
        Err(e) => {
            return MemoryWriteOutcome::NotSaved {
                reason: e.message,
                conflict_note: None,
            };
        }
    };
    if let Err(e) = reject_unsafe_bytes(content.as_bytes()) {
        return MemoryWriteOutcome::NotSaved {
            reason: e.message,
            conflict_note: None,
        };
    }
    let abs = space_root.join(&dest.space_rel);
    if let Err(e) = reject_symlink(&abs) {
        return MemoryWriteOutcome::NotSaved {
            reason: e.message,
            conflict_note: None,
        };
    }

    let _guard = lock_agent_files(space_root);

    let current_bytes = std::fs::read(&abs).unwrap_or_default();
    let current_rev = if abs.is_file() {
        sha256_hex(&current_bytes)
    } else {
        String::new()
    };

    // The writer did not see the current text, so writing over it could lose a change.
    if let Some(expected) = expected_revision
        && !expected.is_empty()
        && expected != current_rev
        && current_bytes != content.as_bytes()
    {
        return preserve_conflict_draft(space_id, space_root, agent_id, &dest.agent_rel, content);
    }

    persist_memory(
        space_id,
        space_root,
        agent_id,
        &dest,
        content,
        expected_revision.is_some() && expected_revision != Some(current_rev.as_str()),
    )
}

/// Merge only unambiguous concurrent edits: identical result, one-sided change,
/// or both sides appending different suffixes onto the same base.
pub fn merge_unambiguous(base: &str, current: &str, proposed: &str) -> Option<String> {
    if current == proposed {
        return Some(current.to_string());
    }
    if current == base {
        return Some(proposed.to_string());
    }
    if proposed == base {
        return Some(current.to_string());
    }
    if let (Some(cur_suf), Some(prop_suf)) =
        (current.strip_prefix(base), proposed.strip_prefix(base))
    {
        if cur_suf.is_empty() {
            return Some(proposed.to_string());
        }
        if prop_suf.is_empty() {
            return Some(current.to_string());
        }
        if cur_suf == prop_suf {
            return Some(current.to_string());
        }
        // Two independent appends: keep current then proposed suffix.
        let mut out = current.to_string();
        if !out.ends_with('\n') && !prop_suf.starts_with('\n') {
            out.push('\n');
        }
        out.push_str(prop_suf);
        return Some(out);
    }
    None
}

fn persist_memory(
    space_id: &str,
    space_root: &Path,
    agent_id: &str,
    dest: &super::classify::ClassifiedDestination,
    content: &str,
    merged: bool,
) -> MemoryWriteOutcome {
    let empty = HashMap::new();
    let rel_under_agents = format!("{agent_id}/{}", dest.agent_rel);
    match save_file(
        space_id,
        space_root,
        &empty,
        "agents",
        &rel_under_agents,
        content,
        None,
    ) {
        Ok(saved) => {
            let _ = checkpoint_space(
                space_root,
                agent_id,
                &format!("Update memory {}", dest.agent_rel),
                Some(&[dest.space_rel.as_str()]),
            );
            MemoryWriteOutcome::Saved {
                path: dest.space_rel.clone(),
                revision: saved.revision,
                merged,
            }
        }
        Err(SpaceFsError::RevisionConflict { .. }) => MemoryWriteOutcome::NotSaved {
            reason: "Memory file changed concurrently".to_string(),
            conflict_note: None,
        },
        Err(e) => MemoryWriteOutcome::NotSaved {
            reason: e.to_string(),
            conflict_note: None,
        },
    }
}

fn preserve_conflict_draft(
    space_id: &str,
    space_root: &Path,
    agent_id: &str,
    agent_rel: &str,
    draft: &str,
) -> MemoryWriteOutcome {
    let stem = agent_rel.trim_end_matches(".md").replace('/', "-");
    let note = format!(
        "memory/conflict-{}-{}.md",
        stem,
        &sha256_hex(draft.as_bytes())[..8]
    );
    match classify_agent_destination(agent_id, &note) {
        Ok(dest) => {
            let saved = persist_memory(space_id, space_root, agent_id, &dest, draft, false);
            match saved {
                MemoryWriteOutcome::Saved { path, .. } => MemoryWriteOutcome::NotSaved {
                    reason: format!(
                        "Concurrent memory edit was ambiguous; kept the current file and saved your draft as {path}"
                    ),
                    conflict_note: Some(path),
                },
                other => other,
            }
        }
        Err(e) => MemoryWriteOutcome::NotSaved {
            reason: e.message,
            conflict_note: None,
        },
    }
}
