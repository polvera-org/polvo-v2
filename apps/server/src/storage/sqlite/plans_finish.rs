use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use super::{SqliteStore, insert_event_tx, now_rfc3339};
use crate::storage::plan_traits::PlanStore;
use crate::types::{
    ClaimedPlanNode, EventEnvelope, NewPlanNotification, NewPlanRun, PlanAttemptRecord,
    PlanNotificationRecord, PlanRunSnapshot,
};

impl SqliteStore {
    pub fn find_attempt_by_child_run(
        &self,
        space_id: &str,
        child_run_id: &str,
    ) -> Result<Option<PlanAttemptRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        load_attempt(
            &conn,
            "SELECT id, space_id, plan_run_id, node_id, child_thread_id, child_run_id, state, result_summary
             FROM plan_attempts WHERE space_id = ?1 AND child_run_id = ?2",
            params![space_id, child_run_id],
        )
    }

    pub fn find_attempt_by_child_thread(
        &self,
        space_id: &str,
        child_thread_id: &str,
    ) -> Result<Option<PlanAttemptRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        load_attempt(
            &conn,
            "SELECT id, space_id, plan_run_id, node_id, child_thread_id, child_run_id, state, result_summary
             FROM plan_attempts WHERE space_id = ?1 AND child_thread_id = ?2
             ORDER BY claimed_at DESC LIMIT 1",
            params![space_id, child_thread_id],
        )
    }

    pub fn finish_attempt(
        &self,
        attempt_id: &str,
        state: &str,
        summary: &str,
    ) -> Result<Option<PlanAttemptRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let current = load_attempt(
            &tx,
            "SELECT id, space_id, plan_run_id, node_id, child_thread_id, child_run_id, state, result_summary
             FROM plan_attempts WHERE id = ?1",
            params![attempt_id],
        )?;
        let Some(attempt) = current else {
            return Ok(None);
        };
        if matches!(attempt.state.as_str(), "succeeded" | "failed" | "cancelled") {
            tx.commit()?;
            return Ok(Some(attempt));
        }
        let now = now_rfc3339();
        tx.execute(
            "UPDATE plan_attempts SET state = ?1, result_summary = ?2, finished_at = ?3 WHERE id = ?4",
            params![state, summary, now, attempt_id],
        )?;
        tx.execute(
            "UPDATE plan_nodes SET state = ?1 WHERE plan_run_id = ?2 AND node_id = ?3",
            params![state, attempt.plan_run_id, attempt.node_id],
        )?;
        refresh_plan_status(&tx, &attempt.plan_run_id, &now)?;
        tx.commit()?;
        drop(conn);
        self.find_attempt_by_id(attempt_id)
    }

    fn find_attempt_by_id(&self, attempt_id: &str) -> Result<Option<PlanAttemptRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        load_attempt(
            &conn,
            "SELECT id, space_id, plan_run_id, node_id, child_thread_id, child_run_id, state, result_summary
             FROM plan_attempts WHERE id = ?1",
            params![attempt_id],
        )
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
        let event = if let Some(thread_id) = note.parent_thread_id.as_deref() {
            Some(insert_event_tx(
                &tx,
                &note.space_id,
                thread_id,
                note.parent_run_id.as_deref(),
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
        space_id: &str,
        plan_run_id: &str,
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
        plan_run_id: &str,
        depends_on: &[String],
    ) -> Result<Vec<(String, String, String)>> {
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
                out.push((dep.clone(), title, summary.unwrap_or_default()));
            }
        }
        Ok(out)
    }
}

fn refresh_plan_status(tx: &rusqlite::Transaction<'_>, plan_run_id: &str, now: &str) -> Result<()> {
    let mut stmt = tx.prepare("SELECT state FROM plan_nodes WHERE plan_run_id = ?1")?;
    let states: Vec<String> = stmt
        .query_map(params![plan_run_id], |row| row.get(0))?
        .collect::<std::result::Result<_, _>>()?;
    let status = if states.iter().any(|s| s == "failed") {
        "failed"
    } else if states.iter().all(|s| s == "succeeded") {
        "succeeded"
    } else {
        "running"
    };
    tx.execute(
        "UPDATE plan_runs SET status = ?1, updated_at = ?2 WHERE id = ?3",
        params![status, now, plan_run_id],
    )?;
    Ok(())
}

fn load_attempt(
    conn: &rusqlite::Connection,
    sql: &str,
    params: impl rusqlite::Params,
) -> Result<Option<PlanAttemptRecord>> {
    conn.query_row(sql, params, |row| {
        Ok(PlanAttemptRecord {
            id: row.get(0)?,
            space_id: row.get(1)?,
            plan_run_id: row.get(2)?,
            node_id: row.get(3)?,
            child_thread_id: row.get(4)?,
            child_run_id: row.get(5)?,
            state: row.get(6)?,
            result_summary: row.get(7)?,
        })
    })
    .optional()
    .map_err(Into::into)
}

impl PlanStore for SqliteStore {
    fn insert_plan_run(&self, run: &NewPlanRun) -> Result<PlanRunSnapshot> {
        SqliteStore::insert_plan_run(self, run)
    }

    fn get_plan_run(&self, space_id: &str, plan_run_id: &str) -> Result<Option<PlanRunSnapshot>> {
        SqliteStore::get_plan_run(self, space_id, plan_run_id)
    }

    fn find_plan_run_by_operation(
        &self,
        space_id: &str,
        operation_id: &str,
    ) -> Result<Option<PlanRunSnapshot>> {
        SqliteStore::find_plan_run_by_operation(self, space_id, operation_id)
    }

    fn list_plan_runs(&self, space_id: &str) -> Result<Vec<PlanRunSnapshot>> {
        SqliteStore::list_plan_runs(self, space_id)
    }

    fn claim_ready_nodes(
        &self,
        space_id: &str,
        plan_run_id: &str,
        cap: usize,
    ) -> Result<Vec<ClaimedPlanNode>> {
        SqliteStore::claim_ready_nodes(self, space_id, plan_run_id, cap)
    }

    fn bind_attempt_launch(
        &self,
        attempt_id: &str,
        child_thread_id: &str,
        child_run_id: &str,
    ) -> Result<()> {
        SqliteStore::bind_attempt_launch(self, attempt_id, child_thread_id, child_run_id)
    }

    fn find_attempt_by_child_run(
        &self,
        space_id: &str,
        child_run_id: &str,
    ) -> Result<Option<PlanAttemptRecord>> {
        SqliteStore::find_attempt_by_child_run(self, space_id, child_run_id)
    }

    fn find_attempt_by_child_thread(
        &self,
        space_id: &str,
        child_thread_id: &str,
    ) -> Result<Option<PlanAttemptRecord>> {
        SqliteStore::find_attempt_by_child_thread(self, space_id, child_thread_id)
    }

    fn finish_attempt(
        &self,
        attempt_id: &str,
        state: &str,
        summary: &str,
    ) -> Result<Option<PlanAttemptRecord>> {
        SqliteStore::finish_attempt(self, attempt_id, state, summary)
    }

    fn record_parent_notification(
        &self,
        note: &NewPlanNotification,
    ) -> Result<Option<EventEnvelope>> {
        SqliteStore::record_parent_notification(self, note)
    }

    fn list_plan_notifications(
        &self,
        space_id: &str,
        plan_run_id: &str,
    ) -> Result<Vec<PlanNotificationRecord>> {
        SqliteStore::list_plan_notifications(self, space_id, plan_run_id)
    }

    fn predecessor_summaries(
        &self,
        plan_run_id: &str,
        depends_on: &[String],
    ) -> Result<Vec<(String, String, String)>> {
        SqliteStore::predecessor_summaries(self, plan_run_id, depends_on)
    }
}
