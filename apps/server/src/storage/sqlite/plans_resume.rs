use anyhow::Result;
use rusqlite::params;

use super::{Storage, now_rfc3339};
use crate::types::{PendingPlanResume, SpaceId, ThreadId};

impl Storage {
    pub fn list_unresumed_plan_notifications(
        &self,
        space_id: Option<&SpaceId>,
        parent_thread_id: Option<&ThreadId>,
    ) -> Result<Vec<PendingPlanResume>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        match (space_id, parent_thread_id) {
            (Some(space), Some(thread)) => query_pending(
                &conn,
                "SELECT id, space_id, plan_run_id, attempt_id, parent_thread_id, node_id, payload_json
                 FROM plan_notifications
                 WHERE resumed_at IS NULL AND space_id = ?1 AND parent_thread_id = ?2
                 ORDER BY created_at ASC",
                params![space, thread],
            ),
            (Some(space), None) => query_pending(
                &conn,
                "SELECT id, space_id, plan_run_id, attempt_id, parent_thread_id, node_id, payload_json
                 FROM plan_notifications
                 WHERE resumed_at IS NULL AND space_id = ?1
                 ORDER BY created_at ASC",
                params![space],
            ),
            (None, Some(thread)) => query_pending(
                &conn,
                "SELECT id, space_id, plan_run_id, attempt_id, parent_thread_id, node_id, payload_json
                 FROM plan_notifications
                 WHERE resumed_at IS NULL AND parent_thread_id = ?1
                 ORDER BY created_at ASC",
                params![thread],
            ),
            (None, None) => query_pending(
                &conn,
                "SELECT id, space_id, plan_run_id, attempt_id, parent_thread_id, node_id, payload_json
                 FROM plan_notifications
                 WHERE resumed_at IS NULL
                 ORDER BY created_at ASC",
                [],
            ),
        }
    }

    pub fn mark_plan_notification_resumed(&self, notification_id: &str) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE plan_notifications SET resumed_at = ?1
             WHERE id = ?2 AND resumed_at IS NULL",
            params![now_rfc3339(), notification_id],
        )?;
        Ok(())
    }

    pub fn mark_parentless_plan_notifications_resumed(&self) -> Result<usize> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let changed = conn.execute(
            "UPDATE plan_notifications SET resumed_at = ?1
             WHERE resumed_at IS NULL AND parent_thread_id IS NULL",
            params![now_rfc3339()],
        )?;
        Ok(changed)
    }
}

fn query_pending<P: rusqlite::Params>(
    conn: &rusqlite::Connection,
    sql: &str,
    params: P,
) -> Result<Vec<PendingPlanResume>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params, pending_from_row)?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

fn pending_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<PendingPlanResume> {
    let payload_json: String = row.get(6)?;
    Ok(PendingPlanResume {
        id: row.get(0)?,
        space_id: row.get(1)?,
        plan_run_id: row.get(2)?,
        attempt_id: row.get(3)?,
        parent_thread_id: row.get(4)?,
        node_id: row.get(5)?,
        payload: serde_json::from_str(&payload_json).unwrap_or_default(),
    })
}
