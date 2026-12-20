use std::ffi::OsStr;
use std::path::Path;

use anyhow::{Result, bail};

use super::WikiIndexManager;
use crate::spaces::git::checkpoint_space;
use crate::types::{AgentId, SpaceId};

/// Commit what an agent changed in the wiki, and refresh the search index if there was something.
pub fn commit_wiki_changes(
    index: &WikiIndexManager,
    space_id: &SpaceId,
    space_root: &Path,
    agent_id: &AgentId,
) -> Result<()> {
    let wiki = space_root.join("wiki");
    // Git runs commands that the config of a nested repository names, and agents write here.
    if has_git_folder(&wiki)? {
        bail!("there is a Git repository inside the wiki");
    }
    if checkpoint_space(
        space_root,
        agent_id.as_str(),
        "Update the wiki",
        Some(&["wiki"]),
    )?
    .is_some()
    {
        index.reindex_space(space_id, &wiki)?;
    }
    Ok(())
}

fn has_git_folder(dir: &Path) -> Result<bool> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_name().eq_ignore_ascii_case(OsStr::new(".git"))
            || (entry.file_type()?.is_dir() && has_git_folder(&entry.path())?)
        {
            return Ok(true);
        }
    }
    Ok(false)
}
