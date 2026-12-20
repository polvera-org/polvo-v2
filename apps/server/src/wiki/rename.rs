use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::spaces::fs::{SpaceFsError, create_file, delete_file, read_file, save_file};
use crate::types::SpaceId;
use crate::wiki::preview_rename;
pub fn normalize_wiki_rel(path: &str) -> Result<String> {
    let trimmed = path.trim().trim_start_matches("wiki/");
    if trimmed.is_empty() || trimmed.contains("..") || trimmed.starts_with('/') {
        bail!("wiki path must be a relative note path");
    }
    Ok(trimmed.to_string())
}

pub fn apply_wiki_rename(
    space_id: &SpaceId,
    space_root: &Path,
    bindings: &HashMap<String, PathBuf>,
    from: &str,
    to: &str,
) -> Result<Vec<String>, SpaceFsError> {
    let from_rel = normalize_wiki_rel(from).map_err(|_| SpaceFsError::InvalidPath)?;
    let to_rel = normalize_wiki_rel(to).map_err(|_| SpaceFsError::InvalidPath)?;
    if from_rel == to_rel {
        return Ok(Vec::new());
    }
    let current = read_file(space_id, space_root, bindings, "wiki", &from_rel)?;
    let text = current.text.unwrap_or_default();
    create_file(space_id, space_root, bindings, "wiki", &to_rel, &text)?;
    let patches = preview_rename(&space_root.join("wiki"), &from_rel, &to_rel)
        .map_err(|_| SpaceFsError::InvalidPath)?;
    let mut updated = vec![format!("wiki/{to_rel}")];
    for patch in patches {
        if patch.path == from_rel {
            continue;
        }
        save_file(
            space_id,
            space_root,
            bindings,
            "wiki",
            &patch.path,
            &patch.updated_text,
            Some(&patch.expected_revision),
        )?;
        updated.push(format!("wiki/{}", patch.path));
    }
    delete_file(space_root, bindings, "wiki", &from_rel)?;
    updated.push(format!("wiki/{from_rel}"));
    Ok(updated)
}
