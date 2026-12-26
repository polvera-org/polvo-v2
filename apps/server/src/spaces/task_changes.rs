//! Writes down when a task changes its status, and which run changed it.

use std::collections::BTreeSet;
use std::path::Path;

use crate::spaces::lock::lock_agent_files;
use crate::spaces::tasks::list_tasks;
use crate::storage::{DoneTask, Storage};
use crate::types::{SpaceId, TaskId};

/// Compares the tasks with what was last written down, and adds a row for each difference. Call it
/// before and after everything that can change a task, so that a difference belongs to what
/// happened in between. `by_owner` holds the tasks that the owner has just changed; any other
/// change is an agent's.
///
/// The caller holds `lock_agent_files`. A failure is only logged: the next call finds the same
/// difference.
///
/// Returns the tasks that moved to done and whose event is still to be raised: only a module above
/// this one can do that.
#[must_use]
pub fn note_task_changes(
    storage: &Storage,
    space_id: &SpaceId,
    space_root: &Path,
    by_owner: &BTreeSet<TaskId>,
) -> Vec<DoneTask> {
    // A space whose folder is out of reach has not lost its tasks.
    if !space_root.join("space.yaml").is_file() {
        return Vec::new();
    }
    let noted = list_tasks(space_root)
        .map_err(Into::into)
        .and_then(|tasks| storage.record_task_changes(space_id, &tasks, by_owner));
    noted.unwrap_or_else(|err| {
        tracing::warn!(%space_id, error = %err, "changes of the tasks were not written down");
        Vec::new()
    })
}

/// The same around a run, and at startup for the runs that the last process left.
#[must_use]
pub fn note_tasks_of_space(storage: &Storage, space_id: &SpaceId) -> Vec<DoneTask> {
    match storage.get_space(space_id) {
        Ok(Some(space)) => {
            let root = Path::new(&space.root_path);
            let _guard = lock_agent_files(root);
            return note_task_changes(storage, space_id, root, &BTreeSet::new());
        }
        Ok(None) => {}
        Err(err) => tracing::warn!(%space_id, error = %err, "the space was not read"),
    }
    Vec::new()
}
