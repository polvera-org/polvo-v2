//! Runs that an agent gave to a teammate: a run with `parent_thread_id` set.

use anyhow::Result;
use rusqlite::{OptionalExtension, params};

use super::{STARTED_BY_A_TEAMMATE, Storage, now_rfc3339};
use crate::types::{AgentId, Delegation, RunError, RunId, RunOutcome, SpaceId, ThreadId};

/// A teammate's turn that has ended, whose result its parent chat has not got yet.
pub struct OwedResult {
    pub run_id: RunId,
    pub thread_id: ThreadId,
    pub agent_id: AgentId,
    /// The title of the teammate's chat: the first line of the task.
    pub title: String,
    pub parent_thread_id: ThreadId,
}

/// How a run ended and the last thing its agent said in it.
pub struct RunEnd {
    pub outcome: RunOutcome,
    pub error: Option<RunError>,
    pub reply: String,
}

impl Storage {
    /// The teammates' turns of a space that have not ended.
    pub fn count_active_delegations(&self, space_id: &SpaceId) -> Result<usize> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM runs
             WHERE space_id = ?1 AND parent_thread_id IS NOT NULL AND outcome IS NULL",
            params![space_id],
            |row| row.get(0),
        )?;
        Ok(count as usize)
    }

    /// Whether a teammate was given this chat.
    pub fn is_delegated_chat(&self, space_id: &SpaceId, thread_id: &ThreadId) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let delegated = conn
            .query_row(
                &format!(
                    "SELECT {STARTED_BY_A_TEAMMATE} FROM threads WHERE space_id = ?1 AND id = ?2"
                ),
                params![space_id, thread_id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(delegated.unwrap_or(false))
    }

    /// Everything a chat gave to teammates, oldest first.
    pub fn list_delegations(
        &self,
        space_id: &SpaceId,
        parent_thread_id: &ThreadId,
    ) -> Result<Vec<Delegation>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT r.id, r.thread_id, r.agent_id, t.title, r.parent_run_id, r.status, r.outcome
             FROM runs r JOIN threads t ON t.id = r.thread_id
             WHERE r.space_id = ?1 AND r.parent_thread_id = ?2
             ORDER BY r.created_at ASC, r.rowid ASC",
        )?;
        let rows = stmt.query_map(params![space_id, parent_thread_id], |row| {
            Ok(Delegation {
                run_id: row.get(0)?,
                thread_id: row.get(1)?,
                agent_id: row.get::<_, AgentId>(2)?.without_space(space_id),
                title: row.get(3)?,
                parent_run_id: row.get(4)?,
                status: row.get(5)?,
                outcome: row.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The results that parent chats of a space have not got, in the order the turns ended.
    pub fn list_owed_results(&self, space_id: &SpaceId) -> Result<Vec<OwedResult>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT r.id, r.thread_id, r.agent_id, t.title, r.parent_thread_id
             FROM runs r JOIN threads t ON t.id = r.thread_id
             WHERE r.space_id = ?1 AND r.parent_thread_id IS NOT NULL
               AND r.outcome IS NOT NULL AND r.result_delivered_at IS NULL
             ORDER BY r.finished_at ASC, r.rowid ASC",
        )?;
        let rows = stmt.query_map(params![space_id], |row| {
            Ok(OwedResult {
                run_id: row.get(0)?,
                thread_id: row.get(1)?,
                agent_id: row.get::<_, AgentId>(2)?.without_space(space_id),
                title: row.get(3)?,
                parent_thread_id: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn mark_result_delivered(&self, run_id: &RunId) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE runs SET result_delivered_at = ?1
             WHERE id = ?2 AND result_delivered_at IS NULL",
            params![now_rfc3339(), run_id],
        )?;
        Ok(())
    }

    /// `None` while the run has not ended, or if it is not of this space.
    pub fn get_run_end(&self, space_id: &SpaceId, run_id: &RunId) -> Result<Option<RunEnd>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let ended: Option<(RunOutcome, Option<String>, Option<String>)> = conn
            .query_row(
                "SELECT outcome, error_code, error_message FROM runs
                 WHERE id = ?1 AND space_id = ?2 AND outcome IS NOT NULL",
                params![run_id, space_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let Some((outcome, code, message)) = ended else {
            return Ok(None);
        };
        // Of this run only: the owner may have written in the chat since.
        let reply: Option<String> = conn
            .query_row(
                "SELECT text FROM messages
                 WHERE run_id = ?1 AND role = 'assistant' AND TRIM(text) != ''
                 ORDER BY created_at DESC, rowid DESC LIMIT 1",
                params![run_id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(Some(RunEnd {
            outcome,
            error: code.map(|code| RunError {
                code,
                message: message.unwrap_or_default(),
            }),
            reply: reply.unwrap_or_default(),
        }))
    }
}
