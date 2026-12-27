use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use tracing::warn;
use uuid::Uuid;

use super::save_files::{TurnEnd, save_working_copy};
use crate::spaces::lock::lock_agent_files;
use crate::spaces::schema::AgentYaml;
use crate::spaces::snapshot::skill_folder_name;
use crate::storage::Storage;
use crate::types::{AgentId, RunId, SpaceId, ThreadId};

/// The files an agent works on during one turn, outside the space.
///
/// `self/` is mounted in the sandbox and belongs to the agent. `base/` is an untouched copy of the
/// same files, and `turn.json` says whose they are. The sandbox sees neither of those two.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkingCopy {
    #[serde(skip)]
    pub dir: PathBuf,
    pub space_id: SpaceId,
    pub agent_id: AgentId,
    pub thread_id: ThreadId,
    pub run_id: RunId,
}

impl WorkingCopy {
    pub fn self_dir(&self) -> PathBuf {
        self.dir.join("self")
    }

    /// Mounted read-only. It exists only while an identity change waits for the owner.
    pub fn waiting_dir(&self) -> PathBuf {
        self.dir.join("waiting")
    }

    pub(super) fn base_dir(&self) -> PathBuf {
        self.dir.join("base")
    }

    /// Without this file, Polvo does not try to save the copy at the next start.
    pub(super) fn turn_file(&self) -> PathBuf {
        self.dir.join("turn.json")
    }

    fn load(dir: &Path) -> Option<Self> {
        let raw = std::fs::read(dir.join("turn.json")).ok()?;
        let mut copy: Self = serde_json::from_slice(&raw).ok()?;
        copy.dir = dir.to_path_buf();
        copy.base_dir().is_dir().then_some(copy)
    }
}

/// Copy the agent's folder and its assigned skills. One run can have several copies, because the
/// run tries again with another model after a failure.
pub fn stage_working_copy(
    workcopies_dir: &Path,
    space_root: &Path,
    space_id: &SpaceId,
    agent_id: &AgentId,
    thread_id: &ThreadId,
    run_id: &RunId,
) -> Result<WorkingCopy> {
    let copy = WorkingCopy {
        dir: workcopies_dir.join(format!("{run_id}-{}", Uuid::new_v4().simple())),
        space_id: space_id.clone(),
        agent_id: agent_id.clone(),
        thread_id: thread_id.clone(),
        run_id: run_id.clone(),
    };
    copy_agent_files(&copy, space_root)
        .inspect_err(|_| {
            let _ = std::fs::remove_dir_all(&copy.dir);
        })
        .with_context(|| format!("failed to create working copy {}", copy.dir.display()))?;
    Ok(copy)
}

fn copy_agent_files(copy: &WorkingCopy, space_root: &Path) -> Result<()> {
    let _guard = lock_agent_files(space_root);
    let agent_dir = space_root.join("agents").join(copy.agent_id.as_str());
    let mut files = files_in(&agent_dir)?.files;
    files.retain(|rel, _| !rel.starts_with("skills/"));

    let yaml: AgentYaml = serde_yaml::from_slice(&std::fs::read(agent_dir.join("agent.yaml"))?)?;
    for skill in yaml.skills.iter().map(|skill| skill_folder_name(skill)) {
        if skill.contains('/') || skill.starts_with('.') {
            continue;
        }
        match path_in_space(space_root, &format!("skills/{skill}")) {
            Ok(dir) => {
                for (rel, file) in files_in(&dir)?.files {
                    files.insert(format!("skills/{skill}/{rel}"), file);
                }
            }
            Err(err) => {
                warn!(agent_id = %copy.agent_id, error = %err, "the agent runs without a skill")
            }
        }
    }

    for root in [copy.self_dir(), copy.base_dir()] {
        std::fs::create_dir_all(&root)?;
        for (rel, from) in &files {
            copy_file(from, &root.join(rel))?;
        }
    }
    std::fs::write(copy.turn_file(), serde_json::to_vec(copy)?)?;
    Ok(())
}

/// Save what a crash left behind. No sandbox of the earlier process may still be running.
pub fn save_leftover_copies(storage: &Storage, workcopies_dir: &Path) -> Result<()> {
    for entry in std::fs::read_dir(workcopies_dir)? {
        let dir = entry?.path();
        let copy = WorkingCopy::load(&dir);
        let space = match &copy {
            Some(copy) => storage.get_space(&copy.space_id)?,
            None => None,
        };
        let root = space.map(|space| PathBuf::from(space.root_path));
        // Older versions let a space be made in a project. Its agents could change the Git config.
        let in_a_project = match &root {
            Some(root) => {
                let root = root.canonicalize().unwrap_or(root.clone());
                !storage.projects_overlapping(&root)?.is_empty()
            }
            None => false,
        };
        let (Some(copy), Some(root), false) = (copy, root, in_a_project) else {
            warn!(path = %dir.display(), "found agent files that Polvo cannot save; it leaves them there");
            continue;
        };
        save_working_copy(storage, &root, &copy, TurnEnd::Unfinished);
    }
    Ok(())
}

/// The place of a file in the space. A link on the way could lead out of it.
pub(super) fn path_in_space(space_root: &Path, rel: &str) -> Result<PathBuf> {
    let mut path = space_root.to_path_buf();
    for part in rel.split('/') {
        path.push(part);
        if path.is_symlink() {
            bail!("{rel} is behind a link in the space.");
        }
    }
    Ok(path)
}

/// Files by path relative to the folder that was listed. A single file is listed under "".
pub(super) type Files = BTreeMap<String, PathBuf>;

#[derive(Default)]
pub(super) struct Listing {
    pub files: Files,
    /// Links, special files and `.git`. Polvo never follows, reads or copies them: a link can point
    /// outside the sandbox, and Git runs commands that a nested `.git/config` names.
    pub skipped: Vec<String>,
}

pub(super) fn files_in(path: &Path) -> Result<Listing> {
    let mut listing = Listing::default();
    if path.symlink_metadata().is_ok() {
        list(path, "", &mut listing)?;
    }
    Ok(listing)
}

fn list(path: &Path, rel: &str, out: &mut Listing) -> Result<()> {
    let kind = std::fs::symlink_metadata(path)?.file_type();
    let name = rel.rsplit('/').next().unwrap_or(rel);
    if name == "__pycache__" {
        // Python rebuilds it whenever a script runs.
    } else if name.eq_ignore_ascii_case(".git") || !(kind.is_dir() || kind.is_file()) {
        out.skipped.push(rel.to_string());
    } else if kind.is_file() {
        out.files.insert(rel.to_string(), path.to_path_buf());
    } else {
        for entry in std::fs::read_dir(path)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_str().context("a file name is not valid UTF-8")?;
            list(&entry.path(), &join(rel, name), out)?;
        }
    }
    Ok(())
}

pub(super) fn join(dir: &str, rel: &str) -> String {
    match (dir, rel) {
        ("", path) | (path, "") => path.to_string(),
        _ => format!("{dir}/{rel}"),
    }
}

/// Compares names, contents and the executable bit.
pub(super) fn same_files(a: &Files, b: &Files) -> Result<bool> {
    if !a.keys().eq(b.keys()) {
        return Ok(false);
    }
    for (a, b) in a.values().zip(b.values()) {
        let (a_meta, b_meta) = (a.metadata()?, b.metadata()?);
        let executable = |meta: &std::fs::Metadata| meta.permissions().mode() & 0o111 != 0;
        if a_meta.len() != b_meta.len()
            || executable(&a_meta) != executable(&b_meta)
            || std::fs::read(a)? != std::fs::read(b)?
        {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Copy one file with its permissions. The target is complete or unchanged, never half written.
pub(super) fn copy_file(from: &Path, to: &Path) -> Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = to.with_file_name(format!(".{}.tmp", Uuid::new_v4().simple()));
    std::fs::copy(from, &tmp)?;
    std::fs::rename(&tmp, to)?;
    Ok(())
}
