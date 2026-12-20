use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use super::plans::change_plan;
use super::{Storage, insert_event_tx, now_rfc3339};
use crate::storage::plan_rules;
use crate::types::{
    AttemptId, AttemptState, EventEnvelope, NewPlanNotification, NodeId, PlanAttemptRecord,
    PlanNotificationRecord, PlanRunId, PredecessorSummary, RunId, SpaceId, ThreadId,
};

impl Storage {
    pub fn list_attempts(
        &self,
        space_id: &SpaceId,
        plan_run_id: &PlanRunId,
    ) -> Result<Vec<PlanAttemptRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        query_attempts(
            &conn,
            "space_id = ?1 AND plan_run_id = ?2 ORDER BY claimed_at ASC, attempt_number ASC",
            params![space_id, plan_run_id],
        )
    }

    pub fn find_attempt_by_child_run(
        &self,
        space_id: &SpaceId,
        child_run_id: &RunId,
    ) -> Result<Option<PlanAttemptRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let found = query_attempts(
            &conn,
            "space_id = ?1 AND child_run_id = ?2",
            params![space_id, child_run_id],
        )?;
        Ok(found.into_iter().next())
    }

    pub fn find_attempt_by_child_thread(
        &self,
        space_id: &SpaceId,
        child_thread_id: &ThreadId,
    ) -> Result<Option<PlanAttemptRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let found = query_attempts(
            &conn,
            "space_id = ?1 AND child_thread_id = ?2 ORDER BY claimed_at DESC LIMIT 1",
            params![space_id, child_thread_id],
        )?;
        Ok(found.into_iter().next())
    }

    /// Does nothing when the try already ended.
    pub fn finish_attempt(
        &self,
        attempt_id: &AttemptId,
        state: AttemptState,
        summary: &str,
    ) -> Result<Option<PlanAttemptRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let Some(mut attempt) = query_attempts(&tx, "id = ?1", params![attempt_id])?.pop() else {
            return Ok(None);
        };
        if !attempt.state.is_finished() {
            attempt = finish_attempt_tx(&tx, attempt, state, summary, &now_rfc3339())?;
        }
        tx.commit()?;
        Ok(Some(attempt))
    }

    pub fn record_parent_notification(
        &self,
        note: &NewPlanNotification,
    ) -> Result<Option<EventEnvelope>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let existing: Option<String> = tx
            .query_row(
                "SELECT id FROM plan_notifications WHERE attempt_id = ?1",
                params![note.attempt_id],
                |row| row.get(0),
            )
            .optional()?;
        if existing.is_some() {
            tx.commit()?;
            return Ok(None);
        }
        let now = now_rfc3339();
        let id = format!("pnote_{}", Uuid::new_v4().simple());
        tx.execute(
            "INSERT INTO plan_notifications (
                id, space_id, plan_run_id, attempt_id, parent_thread_id, parent_run_id,
                node_id, kind, payload_json, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'plan.child_finished', ?8, ?9)",
            params![
                id,
                note.space_id,
                note.plan_run_id,
                note.attempt_id,
                note.parent_thread_id,
                note.parent_run_id,
                note.node_id,
                serde_json::to_string(&note.payload)?,
                now
            ],
        )?;
        let event = if let Some(thread_id) = note.parent_thread_id.as_ref() {
            Some(insert_event_tx(
                &tx,
                &note.space_id,
                thread_id,
                note.parent_run_id.as_ref(),
                "plan.child_finished",
                &note.payload,
                &now,
            )?)
        } else {
            None
        };
        tx.commit()?;
        Ok(event)
    }

    pub fn list_plan_notifications(
        &self,
        space_id: &SpaceId,
        plan_run_id: &PlanRunId,
    ) -> Result<Vec<PlanNotificationRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, plan_run_id, attempt_id, node_id, payload_json
             FROM plan_notifications WHERE space_id = ?1 AND plan_run_id = ?2
             ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map(params![space_id, plan_run_id], |row| {
            let payload_json: String = row.get(4)?;
            Ok(PlanNotificationRecord {
                id: row.get(0)?,
                plan_run_id: row.get(1)?,
                attempt_id: row.get(2)?,
                node_id: row.get(3)?,
                payload: serde_json::from_str(&payload_json).unwrap_or_default(),
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn predecessor_summaries(
        &self,
        plan_run_id: &PlanRunId,
        depends_on: &[NodeId],
    ) -> Result<Vec<PredecessorSummary>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut out = Vec::new();
        for dep in depends_on {
            let row: Option<(String, Option<String>)> = conn
                .query_row(
                    "SELECT n.title, a.result_summary
                     FROM plan_nodes n
                     LEFT JOIN plan_attempts a ON a.id = n.attempt_id
                     WHERE n.plan_run_id = ?1 AND n.node_id = ?2",
                    params![plan_run_id, dep],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            if let Some((title, summary)) = row {
                out.push(PredecessorSummary {
                    node_id: dep.clone(),
                    title,
                    summary: summary.unwrap_or_default(),
                });
            }
        }
        Ok(out)
    }
}

pub(super) fn finish_attempt_tx(
    tx: &rusqlite::Transaction<'_>,
    mut attempt: PlanAttemptRecord,
    state: AttemptState,
    summary: &str,
    now: &str,
) -> Result<PlanAttemptRecord> {
    let mut stored_state = state;
    change_plan(tx, &attempt.space_id, &attempt.plan_run_id, now, |plan| {
        stored_state = plan_rules::finish_attempt(plan, &attempt, state);
        Ok(())
    })?;
    attempt.state = stored_state;
    attempt.result_summary = Some(summary.to_string());
    tx.execute(
        "UPDATE plan_attempts SET state = ?1, result_summary = ?2, finished_at = ?3 WHERE id = ?4",
        params![attempt.state, summary, now, attempt.id],
    )?;
    Ok(attempt)
}

pub(super) fn query_attempts(
    conn: &rusqlite::Connection,
    filter: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<PlanAttemptRecord>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT id, space_id, plan_run_id, node_id, attempt_number,
                child_thread_id, child_run_id, state, result_summary
         FROM plan_attempts WHERE {filter}"
    ))?;
    let rows = stmt.query_map(params, |row| {
        Ok(PlanAttemptRecord {
            id: row.get(0)?,
            space_id: row.get(1)?,
            plan_run_id: row.get(2)?,
            node_id: row.get(3)?,
            attempt_number: row.get(4)?,
            child_thread_id: row.get(5)?,
            child_run_id: row.get(6)?,
            state: row.get(7)?,
            result_summary: row.get(8)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
