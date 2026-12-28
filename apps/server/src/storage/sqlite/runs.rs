use anyhow::{Context, Result};
use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;
use uuid::Uuid;

use super::{Storage, insert_event_tx, now_rfc3339};
use crate::storage::{CancelCommandResult, EnqueueSendResult, NewMessage, StorageError};
use crate::types::{
    API_VERSION, AgentId, CancelAck, EventEnvelope, GivenTask, MessageRole, NOT_TRIED_AGAIN,
    RequestId, RunId, RunOutcome, SendAck, SpaceId, ThreadId,
};

impl Storage {
    pub fn mark_interrupted_on_startup(&self) -> Result<Vec<EventEnvelope>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();

        let pending: Vec<(RunId, SpaceId, ThreadId)> = {
            let mut stmt = tx.prepare(
                "SELECT id, space_id, thread_id FROM runs WHERE status IN ('queued', 'running')",
            )?;
            let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
            rows.collect::<std::result::Result<_, _>>()?
        };

        let mut emitted = Vec::new();
        for (run_id, space_id, thread_id) in pending {
            // What the turn knew of its actions went with the server, but its calls are saved.
            // A harness may name a tool its own way, so the name is looked for in the whole call.
            let called_an_action: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM events WHERE run_id = ?1
                 AND kind = 'tool.started' AND data_json LIKE '%run_action%')",
                params![run_id],
                |row| row.get(0),
            )?;
            let mut message = "Server restarted while run was active".to_string();
            if called_an_action {
                message.push_str(&format!(
                    "\n\nThe turn called an action, which may have had its effect, {NOT_TRIED_AGAIN}"
                ));
            }
            tx.execute(
                "UPDATE runs
                 SET status = 'interrupted',
                     outcome = 'interrupted',
                     error_code = 'server_restarted',
                     error_message = ?3,
                     finished_at = ?1
                 WHERE id = ?2",
                params![now, run_id, message],
            )?;

            let data = json!({
                "outcome": RunOutcome::Interrupted,
                "error": {
                    "code": "server_restarted",
                    "message": message
                }
            });
            let ev = insert_event_tx(
                &tx,
                &space_id,
                &thread_id,
                Some(&run_id),
                "run.finished",
                &data,
                &now,
            )?;
            emitted.push(ev);
        }

        tx.commit()?;
        Ok(emitted)
    }

    /// Whether a run of the thread is active, or ended after `since`.
    pub fn has_run_since(
        &self,
        thread_id: &ThreadId,
        since: DateTime<Utc>,
    ) -> anyhow::Result<bool> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        Ok(conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM runs
             WHERE thread_id = ?1 AND (finished_at IS NULL OR finished_at > ?2))",
            params![
                thread_id,
                since.to_rfc3339_opts(SecondsFormat::Millis, true)
            ],
            |row| row.get(0),
        )?)
    }

    /// Queues a run for a message of the owner.
    pub fn enqueue_send(
        &self,
        space_id: &SpaceId,
        caller_id: &str,
        request_id: &RequestId,
        thread_id: &ThreadId,
        text: &str,
        payload_hash: &str,
    ) -> std::result::Result<EnqueueSendResult, StorageError> {
        let message = NewMessage {
            role: MessageRole::User,
            from_thread_id: None,
            step_outcome: None,
            delegated_by: None,
            source: None,
            posted_as: None,
            text,
        };
        self.enqueue(
            space_id,
            caller_id,
            request_id,
            thread_id,
            message,
            payload_hash,
        )
    }

    /// Queues a run for a message.
    pub fn enqueue(
        &self,
        space_id: &SpaceId,
        caller_id: &str,
        request_id: &RequestId,
        thread_id: &ThreadId,
        message: NewMessage<'_>,
        payload_hash: &str,
    ) -> std::result::Result<EnqueueSendResult, StorageError> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let queued = enqueue_tx(
            &tx,
            space_id,
            caller_id,
            request_id,
            thread_id,
            message,
            payload_hash,
        )?;
        tx.commit()?;
        Ok(queued)
    }

    pub fn record_cancel(
        &self,
        space_id: &SpaceId,
        caller_id: &str,
        request_id: &RequestId,
        run_id: &RunId,
        payload_hash: &str,
    ) -> std::result::Result<CancelCommandResult, StorageError> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;

        let exists: Option<String> = tx
            .query_row(
                "SELECT id FROM runs WHERE id = ?1 AND space_id = ?2",
                params![run_id, space_id],
                |row| row.get(0),
            )
            .optional()?;
        if exists.is_none() {
            return Err(StorageError::RunNotFound);
        }

        let existing_cmd: Option<(String, String)> = tx
            .query_row(
                "SELECT payload_hash, response_json FROM commands
                 WHERE space_id = ?1 AND caller_id = ?2 AND request_id = ?3",
                params![space_id, caller_id, request_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;

        if let Some((stored_hash, stored_json)) = existing_cmd {
            if stored_hash != payload_hash {
                return Err(StorageError::RequestConflict);
            }
            let ack: CancelAck = serde_json::from_str(&stored_json)
                .context("failed to deserialize stored cancel ack")?;
            tx.commit()?;
            return Ok(CancelCommandResult {
                ack,
                replayed: true,
            });
        }

        let now = now_rfc3339();
        let ack = CancelAck {
            v: API_VERSION,
            space_id: space_id.clone(),
            request_id: request_id.clone(),
            run_id: run_id.clone(),
            status: "cancelling".to_string(),
        };
        let ack_json = serde_json::to_string(&ack).context("failed to serialize cancel ack")?;

        tx.execute(
            "INSERT INTO commands (space_id, caller_id, request_id, payload_hash, response_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![space_id, caller_id, request_id, payload_hash, ack_json, now],
        )?;
        tx.commit()?;

        Ok(CancelCommandResult {
            ack,
            replayed: false,
        })
    }
}

/// Queues a run for a message, in a transaction of the caller. An error has written nothing.
pub(super) fn enqueue_tx(
    tx: &Connection,
    space_id: &SpaceId,
    caller_id: &str,
    request_id: &RequestId,
    thread_id: &ThreadId,
    message: NewMessage<'_>,
    payload_hash: &str,
) -> std::result::Result<EnqueueSendResult, StorageError> {
    let NewMessage {
        role,
        from_thread_id,
        step_outcome,
        delegated_by,
        source,
        posted_as,
        text,
    } = message;
    // Check thread exists in this space first (prevents leaking cross-space info).
    let thread_row: Option<(AgentId, Option<String>)> = tx
        .query_row(
            "SELECT agent_id, native_session_id FROM threads WHERE id = ?1 AND space_id = ?2",
            params![thread_id, space_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let (agent_row_id, native_session_id) = thread_row.ok_or(StorageError::ThreadNotFound)?;
    let agent_id = agent_row_id.without_space(space_id);

    let (project_dir, readonly_dir): (String, String) = tx.query_row(
        "SELECT project_dir, readonly_dir FROM spaces WHERE id = ?1",
        params![space_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;

    // Idempotency check BEFORE active-run check.
    let existing_cmd: Option<(String, String)> = tx
        .query_row(
            "SELECT payload_hash, response_json FROM commands
             WHERE space_id = ?1 AND caller_id = ?2 AND request_id = ?3",
            params![space_id, caller_id, request_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;

    if let Some((stored_hash, stored_json)) = existing_cmd {
        if stored_hash != payload_hash {
            return Err(StorageError::RequestConflict);
        }
        let ack: SendAck =
            serde_json::from_str(&stored_json).context("failed to deserialize stored send ack")?;
        return Ok(EnqueueSendResult {
            ack,
            events: Vec::new(),
            replayed: true,
            project_dir,
            readonly_dir,
            agent_id,
            native_session_id,
            source: None,
        });
    }

    // Check for an already active run on this thread.
    let active_run: Option<RunId> = tx
        .query_row(
            "SELECT id FROM runs
             WHERE space_id = ?1 AND thread_id = ?2 AND status IN ('queued', 'running')
             LIMIT 1",
            params![space_id, thread_id],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(run_id) = active_run {
        return Err(StorageError::RunActive { run_id });
    }

    let now = now_rfc3339();
    let run_id: RunId = format!("run_{}", Uuid::new_v4().simple()).into();
    // It now stands where its turn does: after what was said in the chat while it waited.
    let taken_over = match posted_as {
        Some(id) => tx.execute(
            "UPDATE messages SET run_id = ?1, created_at = ?2, updated_at = ?2
             WHERE id = ?3 AND thread_id = ?4 AND run_id IS NULL",
            params![run_id, now, id, thread_id],
        )?,
        None => 0,
    };
    let message_id = match posted_as {
        Some(id) if taken_over == 1 => id.to_string(),
        _ => format!("msg_{}", Uuid::new_v4().simple()),
    };

    // Nothing to add when it was taken over.
    tx.execute(
        "INSERT INTO messages
             (id, space_id, thread_id, run_id, role, from_thread_id, step_outcome, text, status,
              created_at, updated_at, source_service, source_sender)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'completed', ?9, ?9, ?10, ?11)
         ON CONFLICT(id) DO NOTHING",
        params![
            message_id,
            space_id,
            thread_id,
            run_id,
            role,
            from_thread_id,
            step_outcome,
            text,
            now,
            source.map(|s| &s.service),
            source.map(|s| &s.sender)
        ],
    )?;

    tx.execute(
        "INSERT INTO runs (id, space_id, thread_id, agent_id, user_message_id, status, created_at,
                           parent_thread_id, parent_run_id)
         VALUES (?1, ?2, ?3, ?4, ?5, 'queued', ?6, ?7, ?8)",
        params![
            run_id,
            space_id,
            thread_id,
            agent_row_id,
            message_id,
            now,
            delegated_by.map(|(thread, _)| thread),
            delegated_by.map(|(_, run)| run)
        ],
    )?;

    tx.execute(
        "UPDATE threads SET updated_at = ?1 WHERE id = ?2 AND space_id = ?3",
        params![now, thread_id, space_id],
    )?;

    let msg_event = insert_event_tx(
        tx,
        space_id,
        thread_id,
        Some(&run_id),
        "message.created",
        &json!({
            "message_id": message_id,
            "role": role,
            "from_thread_id": from_thread_id,
            "step_outcome": step_outcome,
            "source": source,
            "text": text,
            "status": "completed"
        }),
        &now,
    )?;

    let mut queued = json!({
        "run_id": run_id,
        "user_message_id": message_id
    });
    // A message from outside starts its turn for a workflow step, in a chat that can be open: the
    // page learns it here. Any other turn that somebody waits for starts in a new chat.
    if role == MessageRole::Outside {
        queued["task"] = json!(GivenTask {
            from_thread_id: thread_id.clone(),
            workflow_step: true,
        });
    }
    let run_event = insert_event_tx(
        tx,
        space_id,
        thread_id,
        Some(&run_id),
        "run.queued",
        &queued,
        &now,
    )?;

    let ack = SendAck {
        v: API_VERSION,
        space_id: space_id.clone(),
        request_id: request_id.clone(),
        message_id,
        run_id,
    };
    let ack_json = serde_json::to_string(&ack).context("failed to serialize send ack")?;

    tx.execute(
        "INSERT INTO commands (space_id, caller_id, request_id, payload_hash, response_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![space_id, caller_id, request_id, payload_hash, ack_json, now],
    )?;

    Ok(EnqueueSendResult {
        ack,
        events: vec![msg_event, run_event],
        replayed: false,
        project_dir,
        readonly_dir,
        agent_id,
        native_session_id,
        source: source.cloned(),
    })
}
