//! The files of a space that name an agent by its id. They follow when the id changes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_yaml::Value;

use crate::spaces::schema::{SpaceYaml, atomic_write, replace_in_delegates, sha256_hex};
use crate::spaces::tasks::reassign_tasks;
use crate::types::AgentId;

/// The largest file that runs as a workflow. A larger one is left as it is.
pub(crate) const MAX_WORKFLOW_BYTES: usize = 64 * 1024;

/// A file in `workflows/`, and what it says once its steps name the new id.
pub(super) struct WorkflowText {
    path: PathBuf,
    now: String,
    renamed: String,
}

/// Every workflow file whose steps can take the new id, also those that do not name the agent.
/// One that cannot be changed for certain is left out: the owner has to look at it.
pub(super) fn renamed_workflows(root: &Path, from: &AgentId, to: &AgentId) -> Vec<WorkflowText> {
    let folder = root.join("workflows");
    // Agents write here, and a link could lead to a folder outside the space.
    if !folder.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        return Vec::new();
    }
    let Ok(files) = std::fs::read_dir(&folder) else {
        return Vec::new();
    };
    files
        .flatten()
        .filter(|file| {
            file.path().extension().is_some_and(|ext| ext == "yaml")
                && file
                    .metadata()
                    .is_ok_and(|meta| meta.is_file() && meta.len() <= MAX_WORKFLOW_BYTES as u64)
        })
        .filter_map(|file| {
            let path = file.path();
            let now = std::fs::read_to_string(&path).ok()?;
            let renamed = rename_in_workflow(&now, from, to)?;
            Some(WorkflowText { path, now, renamed })
        })
        .collect()
}

/// The hash of each file, and its hash with the new id.
pub(super) fn hashes(workflows: &[WorkflowText]) -> HashMap<String, String> {
    let hash = |text: &str| sha256_hex(text.as_bytes());
    workflows
        .iter()
        .map(|file| (hash(&file.now), hash(&file.renamed)))
        .collect()
}

/// Writes the new id in every file that names the agent, except its own `agent.yaml`. Adds the
/// paths in the space that changed to `changed`, also those before a write that failed. A second
/// time changes nothing.
pub(super) fn rename_in_files(
    root: &Path,
    from: &AgentId,
    to: &AgentId,
    is_main: bool,
    workflows: &[WorkflowText],
    changed: &mut Vec<String>,
) -> anyhow::Result<()> {
    if is_main {
        let mut space = read_space_yaml(root)?;
        space.main_agent = to.clone();
        let yaml = serde_yaml::to_string(&space)?;
        atomic_write(&root.join("space.yaml"), yaml.as_bytes())?;
        changed.push("space.yaml".to_string());
    }
    replace_in_delegates(root, from, Some(to), changed)?;
    for file in workflows.iter().filter(|file| file.now != file.renamed) {
        // An agent can have written it since it was read.
        if std::fs::read_to_string(&file.path).is_ok_and(|text| text == file.now) {
            atomic_write(&file.path, file.renamed.as_bytes())?;
            let name = file.path.file_name().unwrap_or_default().to_string_lossy();
            changed.push(format!("workflows/{name}"));
        }
    }
    reassign_tasks(root, from, to, changed)?;
    Ok(())
}

pub(super) fn read_space_yaml(root: &Path) -> anyhow::Result<SpaceYaml> {
    let raw = std::fs::read_to_string(root.join("space.yaml"))?;
    Ok(serde_yaml::from_str(&raw)?)
}

/// The text of a workflow with the new id in its steps, and all else as it was, comments too. The
/// same text if no step names the agent. None if the result would say anything else.
fn rename_in_workflow(text: &str, from: &AgentId, to: &AgentId) -> Option<String> {
    let mut wanted: Value = serde_yaml::from_str(text).ok()?;
    let mut is_named = false;
    let steps = wanted.get_mut("steps").and_then(Value::as_sequence_mut);
    for step in steps.into_iter().flatten() {
        let agent = step.get_mut("with").and_then(|with| with.get_mut("agent"));
        if let Some(agent) = agent
            && agent.as_str() == Some(from.as_str())
        {
            *agent = Value::from(to.as_str());
            is_named = true;
        }
    }
    if !is_named {
        return Some(text.to_string());
    }
    let renamed = replace_agent_values(text, from, to);
    let says: Value = serde_yaml::from_str(&renamed).ok()?;
    (says == wanted).then_some(renamed)
}

/// Replaces the id wherever it stands after `agent:`, with or without quotes.
fn replace_agent_values(text: &str, from: &AgentId, to: &AgentId) -> String {
    const KEY: &str = "agent:";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(KEY) {
        let value = rest[at + KEY.len()..].trim_start_matches([' ', '"', '\'']);
        out.push_str(&rest[..rest.len() - value.len()]);
        rest = value;
        let after = value.strip_prefix(from.as_str());
        let is_whole = |after: &&str| {
            !after.starts_with(|c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
        };
        if let Some(after) = after.filter(is_whole) {
            out.push_str(to.as_str());
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rename(text: &str) -> Option<String> {
        rename_in_workflow(text, &"brain".into(), &"nexo".into())
    }

    #[test]
    fn a_workflow_gets_the_new_id_and_keeps_its_comments() {
        let text = "\
# Brain plans, ada builds.
steps:
  - id: plan
    type: agent_turn
    with:
      agent: brain   # the planner
      task: Ask brain-two what to do.
  - id: build
    type: agent_turn
    with: { agent: \"brain\", task: Build it. }
  - id: check
    type: agent_turn
    with: { agent: brain-two, task: Check it. }
";
        let expected = text
            .replace("agent: brain ", "agent: nexo ")
            .replace("\"brain\"", "\"nexo\"");
        assert_eq!(rename(text), Some(expected));
    }

    #[test]
    fn a_workflow_without_the_agent_stays_as_it_is() {
        let text = "steps:\n  - with: { agent: ada, task: 'Write agent: brain' }\n";
        assert_eq!(rename(text).as_deref(), Some(text));
    }

    #[test]
    fn a_workflow_whose_task_would_change_too_is_refused() {
        let text = "steps:\n  - with: { agent: brain, task: 'Write agent: brain' }\n";
        assert_eq!(rename(text), None);
    }

    #[test]
    fn a_workflow_that_names_the_agent_in_another_way_is_refused() {
        let text = "who: &who brain\nsteps:\n  - with: { agent: *who, task: Plan. }\n";
        assert_eq!(rename(text), None);
        assert_eq!(rename("steps: [\n"), None);
    }
}
