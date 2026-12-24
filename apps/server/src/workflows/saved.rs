//! A saved workflow: a file in `workflows/` of a space.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use sandcrab_workflow::Workflow;

use crate::spaces::fs::{SpaceFsError, read_file};
use crate::types::{SpaceId, WorkflowName};

pub(super) const MAX_WORKFLOW_BYTES: usize = 64 * 1024;

/// The file of a workflow, as one read found it.
pub(super) struct SavedWorkflow {
    pub name: WorkflowName,
    pub text: String,
    /// Of the exact bytes of the file.
    pub sha256: String,
}

impl SavedWorkflow {
    pub fn read(&self) -> Result<Workflow> {
        let mut workflow = Workflow::from_yaml(&self.text)?;
        workflow.name = self.name.to_string();
        Ok(workflow)
    }
}

/// Reads `workflows/<name>.yaml` of a space: the only way a workflow comes in.
pub(super) fn saved_workflow(
    space_id: &SpaceId,
    root: &Path,
    name: &WorkflowName,
) -> Result<SavedWorkflow> {
    // Agents write this folder. As for the Files tab: no link out of it, a regular file only,
    // and not a large one.
    let file = format!("{name}.yaml");
    let read =
        read_file(space_id, root, &HashMap::new(), "workflows", &file).map_err(|e| match e {
            SpaceFsError::Io(e) => anyhow!("failed to read workflows/{file}: {e}"),
            _ => anyhow!("there is no file workflows/{file}"),
        })?;
    let text = read
        .text
        .with_context(|| format!("workflows/{file} is not text, or is larger than 2 MiB"))?;
    // A workflow is a page of text. A large one of odd shape keeps the parser busy for long.
    if text.len() > MAX_WORKFLOW_BYTES {
        bail!("workflows/{file} is larger than 64 KiB");
    }
    Ok(SavedWorkflow {
        name: name.clone(),
        text,
        sha256: read.revision,
    })
}
