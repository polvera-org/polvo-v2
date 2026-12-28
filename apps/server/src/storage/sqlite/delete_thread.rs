use rusqlite::{OptionalExtension, params};

use super::Storage;
use super::workflow_runs::has_running_workflow;
use crate::storage::StorageError;
use crate::types::{RunId, SpaceId, ThreadId};

impl Storage {
    /// Deletes a chat with its messages, runs and events. The main chat of an agent and a chat
    /// with a turn or a workflow that has not ended stay. A workflow that starts at the same moment
    /// is seen here, or it finds no chat and its first step fails.
    pub fn delete_thread(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
    ) -> std::result::Result<(), StorageError> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let title: String = tx
            .query_row(
                "SELECT title FROM threads WHERE id = ?1 AND space_id = ?2",
                params![thread_id, space_id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(StorageError::ThreadNotFound)?;
        if title == "Main" {
            return Err(StorageError::MainChat);
        }
        // Before the turn: a step can be a turn of this chat, and the stop of its workflow stops both.
        if has_running_workflow(&tx, thread_id)? {
            return Err(StorageError::WorkflowActive);
        }
        let active_run: Option<RunId> = tx
            .query_row(
                "SELECT id FROM runs
                 WHERE space_id = ?1 AND thread_id = ?2 AND status IN ('queued', 'starting', 'running')
                 LIMIT 1",
                params![space_id, thread_id],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(run_id) = active_run {
            return Err(StorageError::RunActive { run_id });
        }
        tx.execute(
            "DELETE FROM events WHERE space_id = ?1 AND thread_id = ?2",
            params![space_id, thread_id],
        )?;
        // Messages and runs go with the thread.
        tx.execute(
            "DELETE FROM threads WHERE space_id = ?1 AND id = ?2",
            params![space_id, thread_id],
        )?;
        tx.commit()?;
        Ok(())
    }
}
