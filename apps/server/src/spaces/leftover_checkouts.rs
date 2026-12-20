use std::path::{Path, PathBuf};

use crate::storage::Storage;

/// Earlier versions gave overlapping turns a private clone in this folder, next to the project.
const CHECKOUTS_DIR: &str = ".polvo-git-checkouts";

/// Find the clones that earlier versions left next to each space's project folder. They may hold
/// commits that exist nowhere else, so this only reads; nothing in Polvo may delete them.
pub fn find_leftover_checkouts(storage: &Storage) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = storage
        .list_spaces()
        .unwrap_or_default()
        .iter()
        .filter_map(|space| storage.get_space(&space.id).ok().flatten())
        .flat_map(|space| checkouts_next_to(Path::new(&space.project_dir)))
        .collect();
    found.sort();
    found.dedup();
    found
}

fn checkouts_next_to(project: &Path) -> Vec<PathBuf> {
    let project = std::fs::canonicalize(project).unwrap_or_else(|_| project.to_path_buf());
    let (Some(parent), Some(name)) = (project.parent(), project.file_name()) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(parent.join(CHECKOUTS_DIR).join(name)) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect()
}
