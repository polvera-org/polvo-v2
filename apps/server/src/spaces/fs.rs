use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use crate::spaces::schema::{SpaceYaml, atomic_write, sha256_hex};
use crate::types::{API_VERSION, FileEntry, FileReadResponse, FileSaveResponse, SpaceId};

const MAX_TEXT_FILE_BYTES: u64 = 2 * 1024 * 1024; // 2 MiB
/// The folders in the root of a space. Files shows these, and no push puts a file in their place.
pub(super) const SPACE_FOLDERS: [&str; 6] =
    ["projects", "wiki", "tasks", "workflows", "skills", "agents"];
const SKIP_DIRS: &[&str] = &[".git", "node_modules", "target", ".polvo-tmp", "dist"];

/// Files shows no file or folder with such a name, and nothing inside such a folder.
pub(super) fn is_hidden(name: &str) -> bool {
    SKIP_DIRS.contains(&name) || name == ".gitkeep" || name.ends_with(".tmp")
}

#[derive(Debug)]
pub enum SpaceFsError {
    InvalidPath,
    SymlinkEscape,
    NotFound,
    AlreadyExists,
    RevisionConflict {
        current_revision: String,
        current_text: Option<String>,
    },
    MainAgentProtected,
    /// The file on disk is binary or too large to edit, so a text save would destroy it.
    NotText,
    InvalidConfig(String),
    Io(std::io::Error),
}

impl From<std::io::Error> for SpaceFsError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

impl std::fmt::Display for SpaceFsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidPath => write!(f, "invalid or unsafe relative path"),
            Self::SymlinkEscape => write!(f, "path escapes root via symlink"),
            Self::NotFound => write!(f, "file not found"),
            Self::AlreadyExists => write!(f, "file already exists"),
            Self::RevisionConflict { .. } => write!(f, "file revision conflict"),
            Self::MainAgentProtected => write!(f, "cannot delete or invalidate the main agent"),
            Self::NotText => write!(f, "file is binary or too large to edit"),
            Self::InvalidConfig(m) => write!(f, "invalid config: {m}"),
            Self::Io(e) => write!(f, "I/O error: {e}"),
        }
    }
}

impl std::error::Error for SpaceFsError {}

/// Validate a relative path inside a logical root (rejects `..`, absolute paths, NUL, `.git`).
fn validate_rel_path(rel: &str) -> Result<PathBuf, SpaceFsError> {
    if rel.is_empty() || rel.contains('\0') {
        return Err(SpaceFsError::InvalidPath);
    }
    let p = Path::new(rel);
    if p.is_absolute() {
        return Err(SpaceFsError::InvalidPath);
    }
    let mut clean = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_str().ok_or(SpaceFsError::InvalidPath)?;
                if s == ".git" || s == ".polvo-tmp" {
                    return Err(SpaceFsError::InvalidPath);
                }
                clean.push(seg);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(SpaceFsError::InvalidPath);
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(SpaceFsError::InvalidPath);
    }
    Ok(clean)
}

/// Resolve `(root, rel_path)` to a canonical host path strictly confined within its registered root.
pub fn resolve_confined_path(
    space_root: &Path,
    project_bindings: &HashMap<String, PathBuf>,
    root: &str,
    rel_path: &str,
) -> Result<(PathBuf, PathBuf), SpaceFsError> {
    let clean_rel = validate_rel_path(rel_path)?;

    let (base_dir, sub_rel) = match root {
        "wiki" => (space_root.join("wiki"), clean_rel),
        "tasks" => (space_root.join("tasks"), clean_rel),
        "workflows" => (space_root.join("workflows"), clean_rel),
        "skills" => (space_root.join("skills"), clean_rel),
        "agents" => (space_root.join("agents"), clean_rel),
        "projects" => {
            let mut comps = clean_rel.components();
            let first = comps
                .next()
                .and_then(|c| match c {
                    Component::Normal(s) => s.to_str(),
                    _ => None,
                })
                .ok_or(SpaceFsError::InvalidPath)?;
            let proj_root = project_bindings.get(first).ok_or(SpaceFsError::NotFound)?;
            let rest: PathBuf = comps.collect();
            if rest.as_os_str().is_empty() {
                return Err(SpaceFsError::InvalidPath);
            }
            (proj_root.clone(), rest)
        }
        _ => return Err(SpaceFsError::InvalidPath),
    };

    if !base_dir.exists() {
        std::fs::create_dir_all(&base_dir)?;
    }
    let canon_base = std::fs::canonicalize(&base_dir)?;
    let candidate = canon_base.join(&sub_rel);

    // Check symlink escape: canonicalize existing path or nearest existing ancestor
    if candidate.exists() || candidate.symlink_metadata().is_ok() {
        let canon_target =
            std::fs::canonicalize(&candidate).map_err(|_| SpaceFsError::SymlinkEscape)?;
        if !canon_target.starts_with(&canon_base) {
            return Err(SpaceFsError::SymlinkEscape);
        }
        return Ok((canon_base, canon_target));
    }

    // For non-existent target (create), verify every existing ancestor stays inside canon_base
    let mut cur = candidate.parent();
    while let Some(anc) = cur {
        if anc.exists() || anc.symlink_metadata().is_ok() {
            let canon_anc = std::fs::canonicalize(anc).map_err(|_| SpaceFsError::SymlinkEscape)?;
            if !canon_anc.starts_with(&canon_base) {
                return Err(SpaceFsError::SymlinkEscape);
            }
            break;
        }
        cur = anc.parent();
    }

    Ok((canon_base, candidate))
}

fn is_probably_binary(bytes: &[u8]) -> bool {
    bytes.contains(&0) || std::str::from_utf8(bytes).is_err()
}

pub fn list_files(
    space_root: &Path,
    project_bindings: &HashMap<String, PathBuf>,
    root_filter: Option<&str>,
) -> Result<Vec<FileEntry>, SpaceFsError> {
    let roots: Vec<&str> = match root_filter {
        Some(r) => vec![r],
        None => SPACE_FOLDERS.to_vec(),
    };

    let mut entries = Vec::new();
    for root in roots {
        match root {
            "wiki" | "tasks" | "workflows" | "skills" | "agents" => {
                walk_root(&space_root.join(root), root, "", &mut entries)?;
            }
            "projects" => {
                for (alias, path) in project_bindings {
                    walk_root(path, root, &format!("{alias}/"), &mut entries)?;
                }
            }
            _ => return Err(SpaceFsError::InvalidPath),
        }
    }

    entries.sort_by(|a, b| a.full_path.cmp(&b.full_path));
    Ok(entries)
}

/// Adds the files below `dir`. It skips links, and folders that are gone or may not be read.
/// Agents change the files during the walk, so neither is an error.
fn walk_root(
    dir: &Path,
    root: &str,
    prefix: &str,
    out: &mut Vec<FileEntry>,
) -> Result<(), SpaceFsError> {
    let children = match std::fs::read_dir(dir) {
        Ok(children) => children,
        Err(e)
            if matches!(
                e.kind(),
                ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::PermissionDenied
            ) =>
        {
            return Ok(());
        }
        Err(e) => return Err(e.into()),
    };
    for child in children.flatten() {
        let name = child.file_name();
        let (Some(name), Ok(kind)) = (name.to_str(), child.file_type()) else {
            continue;
        };
        if is_hidden(name) {
            continue;
        }
        let path = format!("{prefix}{name}");
        if kind.is_dir() {
            walk_root(&child.path(), root, &format!("{path}/"), out)?;
        } else if kind.is_file() {
            out.push(FileEntry {
                root: root.to_string(),
                full_path: format!("{root}/{path}"),
                path,
                // Not for the others: it costs a look at each file, and a project can have very many.
                size: (root == "agents")
                    .then(|| child.metadata().ok())
                    .flatten()
                    .map(|m| m.len()),
            });
        }
    }
    Ok(())
}

pub fn read_file(
    space_id: &SpaceId,
    space_root: &Path,
    project_bindings: &HashMap<String, PathBuf>,
    root: &str,
    rel_path: &str,
) -> Result<FileReadResponse, SpaceFsError> {
    let (_base, target) = resolve_confined_path(space_root, project_bindings, root, rel_path)?;
    if !target.is_file() {
        return Err(SpaceFsError::NotFound);
    }
    let meta = std::fs::metadata(&target)?;
    let size_bytes = meta.len();
    if size_bytes > MAX_TEXT_FILE_BYTES {
        return Ok(FileReadResponse {
            v: API_VERSION,
            space_id: space_id.clone(),
            root: root.to_string(),
            path: rel_path.to_string(),
            revision: format!("large:{size_bytes}"),
            text: None,
            size_bytes,
            is_binary: true,
        });
    }
    let bytes = std::fs::read(&target)?;
    let revision = sha256_hex(&bytes);
    let binary = is_probably_binary(&bytes);
    let text = if binary {
        None
    } else {
        Some(String::from_utf8_lossy(&bytes).to_string())
    };
    Ok(FileReadResponse {
        v: API_VERSION,
        space_id: space_id.clone(),
        root: root.to_string(),
        path: rel_path.to_string(),
        revision,
        text,
        size_bytes,
        is_binary: binary,
    })
}

pub fn save_file(
    space_id: &SpaceId,
    space_root: &Path,
    project_bindings: &HashMap<String, PathBuf>,
    root: &str,
    rel_path: &str,
    text: &str,
    expected_revision: Option<&str>,
) -> Result<FileSaveResponse, SpaceFsError> {
    let (_base, target) = resolve_confined_path(space_root, project_bindings, root, rel_path)?;

    if target.is_file() {
        if std::fs::metadata(&target)?.len() > MAX_TEXT_FILE_BYTES {
            return Err(SpaceFsError::NotText);
        }
        let current_bytes = std::fs::read(&target)?;
        if is_probably_binary(&current_bytes) {
            return Err(SpaceFsError::NotText);
        }
        let current_rev = sha256_hex(&current_bytes);
        if let Some(expected) = expected_revision
            && expected != current_rev
        {
            return Err(SpaceFsError::RevisionConflict {
                current_revision: current_rev,
                current_text: Some(String::from_utf8_lossy(&current_bytes).to_string()),
            });
        }
    } else if let Some(expected) = expected_revision
        && !expected.is_empty()
    {
        return Err(SpaceFsError::RevisionConflict {
            current_revision: String::new(),
            current_text: None,
        });
    }

    let bytes = text.as_bytes();
    atomic_write(&target, bytes)?;
    let revision = sha256_hex(bytes);

    Ok(FileSaveResponse {
        v: API_VERSION,
        space_id: space_id.clone(),
        root: root.to_string(),
        path: rel_path.to_string(),
        revision,
        size_bytes: bytes.len() as u64,
    })
}

pub fn create_file(
    space_id: &SpaceId,
    space_root: &Path,
    project_bindings: &HashMap<String, PathBuf>,
    root: &str,
    rel_path: &str,
    text: &str,
) -> Result<FileSaveResponse, SpaceFsError> {
    let (_base, target) = resolve_confined_path(space_root, project_bindings, root, rel_path)?;
    // A new task needs a new folder: one that is there could hold the comments of an older task.
    let is_task = root == "tasks"
        && rel_path
            .split_once('/')
            .is_some_and(|(name, file)| file == format!("{name}.md"));
    if target.exists() || is_task && target.parent().is_some_and(Path::exists) {
        return Err(SpaceFsError::AlreadyExists);
    }
    let bytes = text.as_bytes();
    atomic_write(&target, bytes)?;
    let revision = sha256_hex(bytes);
    Ok(FileSaveResponse {
        v: API_VERSION,
        space_id: space_id.clone(),
        root: root.to_string(),
        path: rel_path.to_string(),
        revision,
        size_bytes: bytes.len() as u64,
    })
}

pub fn delete_file(
    space_root: &Path,
    project_bindings: &HashMap<String, PathBuf>,
    root: &str,
    rel_path: &str,
) -> Result<(), SpaceFsError> {
    // Protect main agent's agent.yaml from deletion
    if root == "agents"
        && let Ok(raw) = std::fs::read_to_string(space_root.join("space.yaml"))
        && let Ok(sy) = serde_yaml::from_str::<SpaceYaml>(&raw)
        && rel_path == format!("{}/agent.yaml", sy.main_agent)
    {
        return Err(SpaceFsError::MainAgentProtected);
    }

    let (_base, target) = resolve_confined_path(space_root, project_bindings, root, rel_path)?;
    if !target.is_file() {
        return Err(SpaceFsError::NotFound);
    }
    std::fs::remove_file(&target)?;
    Ok(())
}
