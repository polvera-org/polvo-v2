use anyhow::Result;
use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{Connection, params};

use super::{Storage, now_rfc3339};
use crate::types::{
    API_VERSION, ActivityResponse, AgentId, RunError, RunId, RunOutcome, SpaceId, TaskChange, Turn,
};

impl Storage {
    pub fn get_activity(
        &self,
        space_id: &SpaceId,
        since: DateTime<Utc>,
    ) -> Result<ActivityResponse> {
        let since = since.to_rfc3339_opts(SecondsFormat::Millis, true);
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        Ok(ActivityResponse {
            v: API_VERSION,
            space_id: space_id.clone(),
            counting_since: conn.query_row(
                "SELECT task_changes_since FROM spaces WHERE id = ?1",
                params![space_id],
                |row| row.get(0),
            )?,
            task_changes: load_task_changes(&conn, space_id, &since)?,
            turns: load_turns(&conn, space_id, &since)?,
        })
    }

    /// Notes that the owner has seen how a turn ended. False when the space has no such turn, or
    /// it has not ended.
    pub fn dismiss_run(&self, space_id: &SpaceId, run_id: &RunId) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let found = conn.execute(
            "UPDATE runs SET dismissed_at = COALESCE(dismissed_at, ?1)
             WHERE id = ?2 AND space_id = ?3 AND outcome IS NOT NULL",
            params![now_rfc3339(), run_id, space_id],
        )?;
        Ok(found > 0)
    }
}

fn load_task_changes(
    conn: &Connection,
    space_id: &SpaceId,
    since: &str,
) -> Result<Vec<TaskChange>> {
    let mut stmt = conn.prepare(
        "SELECT task_id, title, status, actor, run_id, thread_id, created_at FROM task_changes
         WHERE space_id = ?1 AND (created_at >= ?2 OR status = 'doing' AND id IN
             (SELECT MAX(id) FROM task_changes WHERE space_id = ?1 GROUP BY task_id))
         ORDER BY id",
    )?;
    let rows = stmt.query_map(params![space_id, since], |row| {
        Ok(TaskChange {
            task_id: row.get(0)?,
            title: row.get(1)?,
            status: row.get(2)?,
            actor: row.get(3)?,
            run_id: row.get(4)?,
            thread_id: row.get(5)?,
            at: row.get(6)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// A restart ends the turns it cut off, which can be hours after they stopped. Those end at their last
/// message or tool call.
fn load_turns(conn: &Connection, space_id: &SpaceId, since: &str) -> Result<Vec<Turn>> {
    let mut stmt = conn.prepare(
        "SELECT id, agent_id, thread_id, started_at, outcome, error_code, error_message,
                CASE WHEN outcome = 'interrupted' THEN MAX(
                    COALESCE(started_at, created_at),
                    COALESCE((SELECT MAX(updated_at) FROM messages
                              WHERE space_id = ?1 AND thread_id = runs.thread_id AND run_id = runs.id), ''),
                    COALESCE((SELECT MAX(created_at) FROM events
                              WHERE kind = 'tool.started' AND run_id = runs.id), ''))
                ELSE finished_at END AS ended_at,
                dismissed_at IS NOT NULL
                    OR parent_thread_id IS NOT NULL AND result_delivered_at IS NOT NULL,
                (SELECT SUM(input_tokens + output_tokens) FROM usage_records WHERE run_id = runs.id)
         FROM runs
         WHERE space_id = ?1 AND (finished_at IS NULL OR finished_at >= ?2)
           AND (ended_at IS NULL OR ended_at >= ?2)
         ORDER BY created_at, rowid",
    )?;
    let rows = stmt.query_map(params![space_id, since], |row| {
        let outcome: Option<RunOutcome> = row.get(4)?;
        let error_code: Option<String> = row.get(5)?;
        let error_message: Option<String> = row.get(6)?;
        let error = RunError {
            code: error_code.clone().unwrap_or_default(),
            message: error_message.clone().unwrap_or_default(),
        };
        Ok(Turn {
            run_id: row.get(0)?,
            agent_id: row.get::<_, AgentId>(1)?.without_space(space_id),
            thread_id: row.get(2)?,
            started_at: row.get(3)?,
            ended_at: row.get(7)?,
            outcome,
            error_code,
            error_message,
            tokens: row.get::<_, Option<i64>>(9)?.map(|n| n as u64),
            limit_reached: outcome == Some(RunOutcome::Failed) && error.is_limit(),
            handled: row.get(8)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
