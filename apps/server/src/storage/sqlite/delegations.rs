//! Runs that were given to a teammate. One that `delegate_task` gave has `parent_thread_id` set,
//! and its result goes back to that chat. One that a workflow step gave has not.

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};

use super::{Storage, now_rfc3339};
use crate::types::{
    AgentId, Delegation, RequestId, RunError, RunId, RunOutcome, SpaceId, Started, ThreadId,
};

/// Who asks when a task is queued for a teammate: the caller of its request id.
pub const TEAMMATE_CALLER: &str = "delegation";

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
    /// The turns of a space that the owner did not start and that have not ended: those that
    /// started with a task from another chat, whether `delegate_task` or a workflow step gave it,
    /// and those that a message from outside started.
    pub fn count_active_teammate_turns(&self, space_id: &SpaceId) -> Result<usize> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM runs r JOIN messages m ON m.id = r.user_message_id
             WHERE r.space_id = ?1 AND r.outcome IS NULL
               AND (m.role = 'outside' OR (m.role = 'teammate' AND m.step_outcome IS NULL))",
            params![space_id],
            |row| row.get(0),
        )?;
        Ok(count as usize)
    }

    /// Those of them that are about something from outside Polvo: a message, or a task of a run
    /// that an event started.
    pub fn count_active_outside_turns(&self, space_id: &SpaceId) -> Result<usize> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM runs r JOIN messages m ON m.id = r.user_message_id
             WHERE r.space_id = ?1 AND r.outcome IS NULL
               AND (m.role = 'outside' OR m.source_service IS NOT NULL)",
            params![space_id],
            |row| row.get(0),
        )?;
        Ok(count as usize)
    }

    /// Whether a chat was given a task by another chat. A result has an outcome; a task has none.
    pub fn is_given_chat(&self, space_id: &SpaceId, thread_id: &ThreadId) -> Result<bool> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        Ok(conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM messages
             WHERE space_id = ?1 AND thread_id = ?2
               AND role = 'teammate' AND step_outcome IS NULL)",
            params![space_id, thread_id],
            |row| row.get(0),
        )?)
    }

    /// Whether a chat holds text from outside Polvo: a message, or a task that a workflow step
    /// gave in a run that an event started. Its agent then acts for nobody but itself: it gives
    /// no task, starts no workflow, runs no action, creates no agent and proposes no change to
    /// itself. A reply of the owner in that chat changes nothing, since the text from outside is
    /// still there.
    pub fn is_outside_chat(&self, space_id: &SpaceId, thread_id: &ThreadId) -> Result<bool> {
        Ok(self.outside_service(space_id, thread_id)?.is_some())
    }

    /// The service that the first text from outside in a chat came from, if there is such a text.
    pub fn outside_service(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
    ) -> Result<Option<String>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        Ok(read_outside_service(&conn, space_id, thread_id)?)
    }

    /// The teammate's turn that an earlier request with this id started, if its chat is still there.
    pub fn teammate_turn_of_request(
        &self,
        space_id: &SpaceId,
        request_id: &RequestId,
    ) -> Result<Option<Started>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let started = conn
            .query_row(
                "SELECT r.thread_id, r.id FROM commands c
                 JOIN runs r ON r.id = json_extract(c.response_json, '$.run_id')
                 WHERE c.space_id = ?1 AND c.caller_id = ?2 AND c.request_id = ?3",
                params![space_id, TEAMMATE_CALLER, request_id],
                |row| {
                    Ok(Started {
                        thread_id: row.get(0)?,
                        run_id: row.get(1)?,
                    })
                },
            )
            .optional()?;
        Ok(started)
    }

    /// The space of a chat, or `None` when the chat is gone.
    pub fn space_of_thread(&self, thread_id: &ThreadId) -> Result<Option<SpaceId>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let space = conn
            .query_row(
                "SELECT space_id FROM threads WHERE id = ?1",
                params![thread_id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(space)
    }

    /// The turn of a chat that was the last to start before `at`: a chat runs one turn at a time,
    /// so it is the turn in which something happened at `at`.
    pub fn turn_at(&self, thread_id: &ThreadId, at: &str) -> Result<Option<RunId>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let run = conn
            .query_row(
                "SELECT id FROM runs WHERE thread_id = ?1 AND created_at <= ?2
                 ORDER BY created_at DESC, rowid DESC LIMIT 1",
                params![thread_id, at],
                |row| row.get(0),
            )
            .optional()?;
        Ok(run)
    }

    /// Everything a chat gave to teammates, oldest first.
    pub fn list_delegations(
        &self,
        space_id: &SpaceId,
        parent_thread_id: &ThreadId,
    ) -> Result<Vec<Delegation>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT r.id, r.thread_id, r.agent_id, t.title, r.parent_run_id, r.created_at, r.status, r.outcome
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
                created_at: row.get(5)?,
                status: row.get(6)?,
                outcome: row.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The results that parent chats of a space have not got, in the order the turns ended.
    pub fn list_owed_results(&self, space_id: &SpaceId) -> Result<Vec<OwedResult>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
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
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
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

/// See [`Storage::outside_service`].
pub(super) fn read_outside_service(
    conn: &Connection,
    space_id: &SpaceId,
    thread_id: &ThreadId,
) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        "SELECT COALESCE(source_service, 'outside Polvo') FROM messages
         WHERE space_id = ?1 AND thread_id = ?2
           AND (role = 'outside' OR source_service IS NOT NULL)
         ORDER BY rowid LIMIT 1",
        params![space_id, thread_id],
        |row| row.get(0),
    )
    .optional()
}

/// Whether what a run does raises no event of Polvo: it is the turn of a workflow's step, or any
/// turn in a chat that holds text from outside, as the chat of an event does.
pub(super) fn starts_no_event(
    conn: &Connection,
    space_id: &SpaceId,
    thread_id: &ThreadId,
    run_id: &RunId,
) -> rusqlite::Result<bool> {
    if read_outside_service(conn, space_id, thread_id)?.is_some() {
        return Ok(true);
    }
    conn.query_row(
        "SELECT m.role = 'teammate' AND m.step_outcome IS NULL AND r.parent_thread_id IS NULL
         FROM runs r JOIN messages m ON m.id = r.user_message_id
         WHERE r.space_id = ?1 AND r.id = ?2",
        params![space_id, run_id],
        |row| row.get(0),
    )
}
