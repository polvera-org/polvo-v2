use anyhow::{Context, Result};
use rusqlite::{OptionalExtension, params};
use serde_json::json;
use uuid::Uuid;

use super::{SqliteStore, insert_event_tx, now_rfc3339};
use crate::storage::traits::{
    CancelCommandResult, EnqueueSendResult, EventsReplay, StorageError, ThreadRunStore,
};
use crate::types::{
    API_VERSION, CancelAck, EventEnvelope, RunError, RunOutcome, SendAck, ThreadInfo,
    ThreadSnapshot,
};

impl SqliteStore {
    pub fn enqueue_send(
        &self,
        space_id: &str,
        caller_id: &str,
        request_id: &str,
        thread_id: &str,
        text: &str,
        payload_hash: &str,
    ) -> std::result::Result<EnqueueSendResult, StorageError> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;

        // Check thread exists in this space first (prevents leaking cross-space info).
        let thread_row: Option<(String, Option<String>)> = tx
            .query_row(
                "SELECT agent_id, native_session_id FROM threads WHERE id = ?1 AND space_id = ?2",
                params![thread_id, space_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let (agent_id, native_session_id) = thread_row.ok_or(StorageError::ThreadNotFound)?;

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
            let ack: SendAck = serde_json::from_str(&stored_json)
                .context("failed to deserialize stored send ack")?;
            tx.commit()?;
            return Ok(EnqueueSendResult {
                ack,
                events: Vec::new(),
                replayed: true,
                project_dir,
                readonly_dir,
                agent_id,
                native_session_id,
            });
        }

        // Check for an already active run on this thread.
        let active_run: Option<String> = tx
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
        let message_id = format!("msg_{}", Uuid::new_v4().simple());
        let run_id = format!("run_{}", Uuid::new_v4().simple());

        tx.execute(
            "INSERT INTO messages (id, space_id, thread_id, run_id, role, text, status, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 'user', ?5, 'completed', ?6, ?6)",
            params![message_id, space_id, thread_id, run_id, text, now],
        )?;

        tx.execute(
            "INSERT INTO runs (id, space_id, thread_id, agent_id, user_message_id, status, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'queued', ?6)",
            params![run_id, space_id, thread_id, agent_id, message_id, now],
        )?;

        tx.execute(
            "UPDATE threads SET updated_at = ?1 WHERE id = ?2 AND space_id = ?3",
            params![now, thread_id, space_id],
        )?;

        let msg_event = insert_event_tx(
            &tx,
            space_id,
            thread_id,
            Some(&run_id),
            "message.created",
            &json!({
                "message_id": message_id,
                "role": "user",
                "text": text,
                "status": "completed"
            }),
            &now,
        )?;

        let run_event = insert_event_tx(
            &tx,
            space_id,
            thread_id,
            Some(&run_id),
            "run.queued",
            &json!({
                "run_id": run_id,
                "user_message_id": message_id
            }),
            &now,
        )?;

        let ack = SendAck {
            v: API_VERSION,
            space_id: space_id.to_string(),
            request_id: request_id.to_string(),
            message_id,
            run_id,
        };
        let ack_json = serde_json::to_string(&ack).context("failed to serialize send ack")?;

        tx.execute(
            "INSERT INTO commands (space_id, caller_id, request_id, payload_hash, response_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![space_id, caller_id, request_id, payload_hash, ack_json, now],
        )?;

        tx.commit()?;

        Ok(EnqueueSendResult {
            ack,
            events: vec![msg_event, run_event],
            replayed: false,
            project_dir,
            readonly_dir,
            agent_id,
            native_session_id,
        })
    }

    pub fn record_cancel(
        &self,
        space_id: &str,
        caller_id: &str,
        request_id: &str,
        run_id: &str,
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
            space_id: space_id.to_string(),
            request_id: request_id.to_string(),
            run_id: run_id.to_string(),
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

impl ThreadRunStore for SqliteStore {
    fn mark_interrupted_on_startup(&self) -> Result<Vec<EventEnvelope>> {
        SqliteStore::mark_interrupted_on_startup(self)
    }

    fn get_thread_snapshot(
        &self,
        space_id: &str,
        thread_id: &str,
    ) -> std::result::Result<ThreadSnapshot, StorageError> {
        SqliteStore::get_thread_snapshot(self, space_id, thread_id)
    }

    fn create_thread(&self, space_id: &str, agent_id: &str, title: &str) -> Result<ThreadInfo> {
        SqliteStore::create_thread(self, space_id, agent_id, title)
    }

    fn list_threads(&self, space_id: &str) -> Result<Vec<ThreadInfo>> {
        SqliteStore::list_threads(self, space_id)
    }

    fn enqueue_send(
        &self,
        space_id: &str,
        caller_id: &str,
        request_id: &str,
        thread_id: &str,
        text: &str,
        payload_hash: &str,
    ) -> std::result::Result<EnqueueSendResult, StorageError> {
        SqliteStore::enqueue_send(
            self,
            space_id,
            caller_id,
            request_id,
            thread_id,
            text,
            payload_hash,
        )
    }

    fn record_cancel(
        &self,
        space_id: &str,
        caller_id: &str,
        request_id: &str,
        run_id: &str,
        payload_hash: &str,
    ) -> std::result::Result<CancelCommandResult, StorageError> {
        SqliteStore::record_cancel(self, space_id, caller_id, request_id, run_id, payload_hash)
    }

    fn record_run_started(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: &str,
    ) -> Result<Option<EventEnvelope>> {
        SqliteStore::record_run_started(self, space_id, thread_id, run_id)
    }

    fn record_assistant_message_created(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: &str,
        message_id: &str,
        role: &str,
        text: &str,
    ) -> Result<EventEnvelope> {
        SqliteStore::record_assistant_message_created(
            self, space_id, thread_id, run_id, message_id, role, text,
        )
    }

    fn record_message_delta(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: &str,
        message_id: &str,
        text: &str,
    ) -> Result<EventEnvelope> {
        SqliteStore::record_message_delta(self, space_id, thread_id, run_id, message_id, text)
    }

    fn record_message_completed(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: &str,
        message_id: &str,
        text: &str,
    ) -> Result<EventEnvelope> {
        SqliteStore::record_message_completed(self, space_id, thread_id, run_id, message_id, text)
    }

    fn record_simple_event(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: Option<&str>,
        kind: &str,
        data: &serde_json::Value,
    ) -> Result<EventEnvelope> {
        SqliteStore::record_simple_event(self, space_id, thread_id, run_id, kind, data)
    }

    fn record_run_usage(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: &str,
        input_tokens: u64,
        output_tokens: u64,
    ) -> Result<EventEnvelope> {
        SqliteStore::record_run_usage(
            self,
            space_id,
            thread_id,
            run_id,
            input_tokens,
            output_tokens,
        )
    }

    fn update_native_session_id(
        &self,
        space_id: &str,
        thread_id: &str,
        native_session_id: &str,
    ) -> Result<()> {
        SqliteStore::update_native_session_id(self, space_id, thread_id, native_session_id)
    }

    fn record_run_finished(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: &str,
        outcome: RunOutcome,
        error: Option<RunError>,
    ) -> Result<Option<EventEnvelope>> {
        SqliteStore::record_run_finished(self, space_id, thread_id, run_id, outcome, error)
    }

    fn set_min_cursor_for_test(&self, space_id: &str, min_cursor: i64) -> Result<()> {
        SqliteStore::set_min_cursor_for_test(self, space_id, min_cursor)
    }

    fn get_events_after(&self, space_id: &str, after_cursor: i64) -> Result<EventsReplay> {
        SqliteStore::get_events_after(self, space_id, after_cursor)
    }
}
