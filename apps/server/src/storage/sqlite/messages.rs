use anyhow::Result;
use rusqlite::params;
use serde_json::json;

use super::{Storage, insert_event_tx, now_rfc3339, outcome_to_str};
use crate::types::{EventEnvelope, RunError, RunId, RunOutcome, SpaceId, ThreadId};

impl Storage {
    pub fn record_run_started(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        run_id: &RunId,
    ) -> Result<Option<EventEnvelope>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();
        let changed = tx.execute(
            "UPDATE runs SET status = 'running', started_at = ?1
             WHERE id = ?2 AND space_id = ?3 AND status = 'queued'",
            params![now, run_id, space_id],
        )?;
        if changed == 0 {
            tx.commit()?;
            return Ok(None);
        }
        let ev = insert_event_tx(
            &tx,
            space_id,
            thread_id,
            Some(run_id),
            "run.started",
            &json!({ "run_id": run_id }),
            &now,
        )?;
        tx.commit()?;
        Ok(Some(ev))
    }

    pub fn record_assistant_message_created(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        run_id: &RunId,
        message_id: &str,
        role: &str,
        text: &str,
    ) -> Result<EventEnvelope> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();
        tx.execute(
            "INSERT OR IGNORE INTO messages (id, space_id, thread_id, run_id, role, text, status, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'streaming', ?7, ?7)",
            params![message_id, space_id, thread_id, run_id, role, text, now],
        )?;
        let ev = insert_event_tx(
            &tx,
            space_id,
            thread_id,
            Some(run_id),
            "message.created",
            &json!({
                "message_id": message_id,
                "role": role,
                "text": text,
                "status": "streaming"
            }),
            &now,
        )?;
        tx.commit()?;
        Ok(ev)
    }

    pub fn record_message_delta(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        run_id: &RunId,
        message_id: &str,
        text: &str,
    ) -> Result<EventEnvelope> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();
        tx.execute(
            "UPDATE messages SET text = text || ?1, updated_at = ?2 WHERE id = ?3 AND space_id = ?4",
            params![text, now, message_id, space_id],
        )?;
        let ev = insert_event_tx(
            &tx,
            space_id,
            thread_id,
            Some(run_id),
            "message.delta",
            &json!({
                "message_id": message_id,
                "text": text
            }),
            &now,
        )?;
        tx.commit()?;
        Ok(ev)
    }

    pub fn record_message_completed(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        run_id: &RunId,
        message_id: &str,
        text: &str,
    ) -> Result<EventEnvelope> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();
        tx.execute(
            "UPDATE messages SET text = ?1, status = 'completed', updated_at = ?2
             WHERE id = ?3 AND space_id = ?4",
            params![text, now, message_id, space_id],
        )?;
        let ev = insert_event_tx(
            &tx,
            space_id,
            thread_id,
            Some(run_id),
            "message.completed",
            &json!({
                "message_id": message_id,
                "text": text
            }),
            &now,
        )?;
        tx.commit()?;
        Ok(ev)
    }

    pub fn record_simple_event(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        run_id: Option<&RunId>,
        kind: &str,
        data: &serde_json::Value,
    ) -> Result<EventEnvelope> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();
        let ev = insert_event_tx(&tx, space_id, thread_id, run_id, kind, data, &now)?;
        tx.commit()?;
        Ok(ev)
    }

    pub fn record_run_usage(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        run_id: &RunId,
        input_tokens: u64,
        output_tokens: u64,
    ) -> Result<EventEnvelope> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();
        tx.execute(
            "UPDATE runs SET input_tokens = ?1, output_tokens = ?2 WHERE id = ?3 AND space_id = ?4",
            params![input_tokens as i64, output_tokens as i64, run_id, space_id],
        )?;
        let ev = insert_event_tx(
            &tx,
            space_id,
            thread_id,
            Some(run_id),
            "run.usage",
            &json!({
                "input_tokens": input_tokens,
                "output_tokens": output_tokens
            }),
            &now,
        )?;
        tx.commit()?;
        Ok(ev)
    }

    pub fn update_native_session_id(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        native_session_id: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE threads SET native_session_id = ?1, updated_at = ?2 WHERE id = ?3 AND space_id = ?4",
            params![native_session_id, now_rfc3339(), thread_id, space_id],
        )?;
        Ok(())
    }

    /// Ensures at most one terminal `run.finished` event per run.
    pub fn record_run_finished(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        run_id: &RunId,
        outcome: RunOutcome,
        error: Option<RunError>,
    ) -> Result<Option<EventEnvelope>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();
        let outcome_str = outcome_to_str(&outcome);
        let (err_code, err_msg) = match &error {
            Some(e) => (Some(e.code.as_str()), Some(e.message.as_str())),
            None => (None, None),
        };
        let changed = tx.execute(
            "UPDATE runs
             SET status = ?1, outcome = ?1, error_code = ?2, error_message = ?3, finished_at = ?4
             WHERE id = ?5 AND space_id = ?6 AND outcome IS NULL",
            params![outcome_str, err_code, err_msg, now, run_id, space_id],
        )?;
        if changed == 0 {
            tx.commit()?;
            return Ok(None);
        }
        let mut data = json!({ "outcome": outcome_str });
        if let Some(e) = &error {
            data["error"] = json!({ "code": e.code, "message": e.message });
        }
        let ev = insert_event_tx(
            &tx,
            space_id,
            thread_id,
            Some(run_id),
            "run.finished",
            &data,
            &now,
        )?;
        tx.commit()?;
        Ok(Some(ev))
    }
}
