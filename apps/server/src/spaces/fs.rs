use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use crate::spaces::schema::{SpaceYaml, atomic_write, sha256_hex};
use crate::types::{API_VERSION, FileEntry, FileReadResponse, FileSaveResponse};

const MAX_TEXT_FILE_BYTES: u64 = 2 * 1024 * 1024; // 2 MiB
const SKIP_DIRS: &[&str] = &[".git", "node_modules", "target", ".polvo-tmp", "dist"];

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
            let proj_root = project_bindings
                .get(first)
                .ok_or(SpaceFsError::NotFound)?;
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
        let canon_target = std::fs::canonicalize(&candidate).map_err(|_| SpaceFsError::SymlinkEscape)?;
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
    let sample = &bytes[..bytes.len().min(8192)];
    sample.contains(&0) || std::str::from_utf8(sample).is_err()
}

pub fn list_files(
    space_root: &Path,
    project_bindings: &HashMap<String, PathBuf>,
    root_filter: Option<&str>,
) -> Result<Vec<FileEntry>, SpaceFsError> {
    let roots: Vec<&str> = match root_filter {
        Some(r) => vec![r],
        None => vec!["projects", "wiki", "skills", "agents"],
    };

    let mut entries = Vec::new();
    for root in roots {
        match root {
            "wiki" | "skills" | "agents" => {
                let dir = space_root.join(root);
                if dir.is_dir() {
                    let canon_base = std::fs::canonicalize(&dir)?;
                    walk_root(&canon_base, &canon_base, root, "", &mut entries)?;
                }
            }
            "projects" => {
                let mut aliases: Vec<(&String, &PathBuf)> = project_bindings.iter().collect();
                aliases.sort_by(|a, b| a.0.cmp(b.0));
                for (alias, path) in aliases {
                    if path.is_dir() {
                        if let Ok(canon_base) = std::fs::canonicalize(path) {
                            walk_root(&canon_base, &canon_base, "projects", alias, &mut entries)?;
                        }
                    }
                }
            }
            _ => return Err(SpaceFsError::InvalidPath),
        }
    }

    entries.sort_by(|a, b| a.full_path.cmp(&b.full_path));
    Ok(entries)
}

fn walk_root(
    canon_base: &Path,
    dir: &Path,
    root: &str,
    prefix: &str,
    out: &mut Vec<FileEntry>,
) -> Result<(), SpaceFsError> {
    let mut children: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    children.sort();

    for path in children {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if SKIP_DIRS.contains(&name) || name == ".gitkeep" || name.ends_with(".tmp") {
            continue;
        }
        // Skip symlinks that escape canon_base
        let Ok(canon_child) = std::fs::canonicalize(&path) else {
            continue;
        };
        if !canon_child.starts_with(canon_base) {
            continue;
        }

        let rel_inside = canon_child
            .strip_prefix(canon_base)
            .unwrap_or(&canon_child)
            .to_string_lossy()
            .replace('\\', "/");
        let rel_path = if prefix.is_empty() {
            rel_inside
        } else {
            format!("{prefix}/{rel_inside}")
        };
        let full_path = format!("{root}/{rel_path}");

        if canon_child.is_dir() {
            walk_root(canon_base, &canon_child, root, prefix, out)?;
        } else if canon_child.is_file() {
            let meta = std::fs::metadata(&canon_child)?;
            let size_bytes = meta.len();
            let revision = if size_bytes <= MAX_TEXT_FILE_BYTES {
                std::fs::read(&canon_child).ok().map(|b| sha256_hex(&b))
            } else {
                None
            };
            out.push(FileEntry {
                root: root.to_string(),
                path: rel_path,
                full_path,
                is_dir: false,
                size_bytes,
                revision,
            });
        }
    }
    Ok(())
}

pub fn read_file(
    space_id: &str,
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
            space_id: space_id.to_string(),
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
        space_id: space_id.to_string(),
        root: root.to_string(),
        path: rel_path.to_string(),
        revision,
        text,
        size_bytes,
        is_binary: binary,
    })
}

pub fn save_file(
    space_id: &str,
    space_root: &Path,
    project_bindings: &HashMap<String, PathBuf>,
    root: &str,
    rel_path: &str,
    text: &str,
    expected_revision: Option<&str>,
) -> Result<FileSaveResponse, SpaceFsError> {
    let (_base, target) = resolve_confined_path(space_root, project_bindings, root, rel_path)?;

    if target.is_file() {
        let current_bytes = std::fs::read(&target)?;
        let current_rev = sha256_hex(&current_bytes);
        if let Some(expected) = expected_revision {
            if expected != current_rev {
                let current_text = if is_probably_binary(&current_bytes) {
                    None
                } else {
                    Some(String::from_utf8_lossy(&current_bytes).to_string())
                };
                return Err(SpaceFsError::RevisionConflict {
                    current_revision: current_rev,
                    current_text,
                });
            }
        }
    } else if let Some(expected) = expected_revision {
        if !expected.is_empty() {
            return Err(SpaceFsError::RevisionConflict {
                current_revision: String::new(),
                current_text: None,
            });
        }
    }

    let bytes = text.as_bytes();
    atomic_write(&target, bytes)?;
    let revision = sha256_hex(bytes);

    Ok(FileSaveResponse {
        v: API_VERSION,
        space_id: space_id.to_string(),
        root: root.to_string(),
        path: rel_path.to_string(),
        revision,
        size_bytes: bytes.len() as u64,
    })
}

pub fn create_file(
    space_id: &str,
    space_root: &Path,
    project_bindings: &HashMap<String, PathBuf>,
    root: &str,
    rel_path: &str,
    text: &str,
) -> Result<FileSaveResponse, SpaceFsError> {
    let (_base, target) = resolve_confined_path(space_root, project_bindings, root, rel_path)?;
    if target.exists() {
        return Err(SpaceFsError::AlreadyExists);
    }
    let bytes = text.as_bytes();
    atomic_write(&target, bytes)?;
    let revision = sha256_hex(bytes);
    Ok(FileSaveResponse {
        v: API_VERSION,
        space_id: space_id.to_string(),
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
    if root == "agents" {
        if let Ok(raw) = std::fs::read_to_string(space_root.join("space.yaml")) {
            if let Ok(sy) = serde_yaml::from_str::<SpaceYaml>(&raw) {
                if rel_path == format!("{}/agent.yaml", sy.main_agent) {
                    return Err(SpaceFsError::MainAgentProtected);
                }
            }
        }
    }

    let (_base, target) = resolve_confined_path(space_root, project_bindings, root, rel_path)?;
    if !target.is_file() {
        return Err(SpaceFsError::NotFound);
    }
    std::fs::remove_file(&target)?;
    Ok(())
}
