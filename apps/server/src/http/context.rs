use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::http::AppState;
use crate::spaces::snapshot::build_launch_snapshot;
use crate::types::{AgentId, ContextSummary, SpaceId};

pub fn context_summary_for(
    state: &AppState,
    space_id: &SpaceId,
    agent_id: &AgentId,
) -> Option<ContextSummary> {
    let rec = state.storage.get_space(space_id).ok().flatten()?;
    if rec.root_path.is_empty() {
        return None;
    }
    let root = PathBuf::from(&rec.root_path);
    let bindings = state.storage.project_folders(space_id);
    let bound: HashSet<String> = state
        .storage
        .list_service_credentials(space_id)
        .unwrap_or_default()
        .into_iter()
        .map(|cred| cred.alias)
        .collect();
    let snap = build_launch_snapshot(&root, space_id, agent_id, &bindings, &bound).ok()?;
    Some(ContextSummary {
        agent_name: snap.agent.name,
        model: snap.agent.model,
        harness: snap.agent.harness,
        soul_loaded: !snap.agent.soul.trim().is_empty(),
        memory_notes: count_markdown(&snap.memory_dir),
        skills: snap.skills,
        projects: snap
            .projects
            .into_iter()
            .map(|project| project.alias)
            .collect(),
        wiki_notes: count_markdown(&snap.wiki_dir),
    })
}

/// The notes in a folder and the folders inside it.
fn count_markdown(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| {
            let path = entry.path();
            // Not for a link, which could lead back here.
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                return count_markdown(&path);
            }
            let is_note = path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("md"));
            usize::from(is_note)
        })
        .sum()
}
