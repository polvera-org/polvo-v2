use std::path::Path;

use anyhow::Result;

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
    if checkpoint_space(
        space_root,
        agent_id.as_str(),
        "Update the wiki",
        Some(&["wiki"]),
    )?
    .is_some()
    {
        index.reindex_space(space_id, &space_root.join("wiki"))?;
    }
    Ok(())
}
