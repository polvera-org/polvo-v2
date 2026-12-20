use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use crate::spaces::fs::{SpaceFsError, save_file};
use crate::spaces::git::{checkpoint_space, git_run};
use crate::spaces::schema::sha256_hex;

use super::classify::{
    DestinationKind, classify_agent_destination, reject_symlink, reject_unsafe_bytes,
};

/// How many commits back to look for the text a turn started from.
const BASE_SEARCH_COMMITS: &str = "200";

static MEMORY_LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();

/// One lock per space. A memory write reads the file, merges and saves it, so two writes must
/// not interleave. Lock order is always this lock, then the checkpoint lock of the repository.
fn memory_lock_for(space_root: &Path) -> Arc<Mutex<()>> {
    let canon = std::fs::canonicalize(space_root).unwrap_or_else(|_| space_root.to_path_buf());
    let mut map = MEMORY_LOCKS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    map.entry(canon)
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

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

    let lock = memory_lock_for(space_root);
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

    let current_bytes = std::fs::read(&abs).unwrap_or_default();
    let current_rev = if abs.is_file() {
        sha256_hex(&current_bytes)
    } else {
        String::new()
    };
    let current_text = String::from_utf8_lossy(&current_bytes).to_string();

    let to_write = match expected_revision {
        Some(exp) if !exp.is_empty() && exp != current_rev => {
            match resolve_conflict(space_root, &dest.space_rel, exp, &current_text, content) {
                ConflictResolution::Merged(text) => text,
                ConflictResolution::KeepCurrentPreserveDraft => {
                    return preserve_conflict_draft(
                        space_id,
                        space_root,
                        agent_id,
                        &dest.agent_rel,
                        content,
                    );
                }
            }
        }
        _ => content.to_string(),
    };

    persist_memory(
        space_id,
        space_root,
        agent_id,
        &dest,
        &to_write,
        expected_revision.is_some() && expected_revision != Some(current_rev.as_str()),
    )
}

enum ConflictResolution {
    Merged(String),
    KeepCurrentPreserveDraft,
}

fn resolve_conflict(
    space_root: &Path,
    space_rel: &str,
    expected_revision: &str,
    current: &str,
    proposed: &str,
) -> ConflictResolution {
    if current == proposed {
        return ConflictResolution::Merged(current.to_string());
    }
    // Without the text the writer started from, nothing can be merged safely.
    if let Some(base) = recover_base_text(space_root, space_rel, expected_revision)
        && let Some(merged) = merge_unambiguous(&base, current, proposed)
    {
        return ConflictResolution::Merged(merged);
    }
    ConflictResolution::KeepCurrentPreserveDraft
}

fn recover_base_text(
    space_root: &Path,
    space_rel: &str,
    expected_revision: &str,
) -> Option<String> {
    // Other turns of the same agent have saved and committed since this one started, so the
    // base text is somewhere in the history of the file, not only at `HEAD`.
    let commits = git_run(
        space_root,
        &[
            "log",
            "--format=%H",
            "-n",
            BASE_SEARCH_COMMITS,
            "--",
            space_rel,
        ],
    )
    .ok()?;
    commits.lines().find_map(|commit| {
        let shown = git_run(space_root, &["show", &format!("{commit}:{space_rel}")]).ok()?;
        (sha256_hex(shown.as_bytes()) == expected_revision).then_some(shown)
    })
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
