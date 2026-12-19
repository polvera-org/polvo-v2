use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::http::AppState;
use crate::spaces::snapshot::build_launch_snapshot;
use crate::types::ContextSummary;

pub fn context_summary_for(
    state: &AppState,
    space_id: &str,
    agent_id: &str,
) -> Option<ContextSummary> {
    let rec = state.storage.get_space(space_id).ok().flatten()?;
    if rec.root_path.is_empty() {
        return None;
    }
    let agent_id = agent_id
        .strip_prefix(&format!("{space_id}:"))
        .unwrap_or(agent_id);
    let root = PathBuf::from(&rec.root_path);
    let bindings: HashMap<String, PathBuf> = state
        .storage
        .list_project_bindings(space_id)
        .unwrap_or_default()
        .into_iter()
        .map(|(_pid, alias, local_path, _kind)| (alias, PathBuf::from(local_path)))
        .collect();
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
        skills: snap
            .skills
            .into_iter()
            .map(|skill| skill.skill_id)
            .collect(),
        projects: snap
            .projects
            .into_iter()
            .map(|project| project.alias)
            .collect(),
        wiki_notes: count_markdown(&snap.wiki_dir),
    })
}

fn count_markdown(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| {
            entry
                .path()
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        })
        .count()
}
