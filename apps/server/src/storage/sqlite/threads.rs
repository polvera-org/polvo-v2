use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use serde_json::json;
use uuid::Uuid;

use super::{SqliteStore, ensure_agent_row, insert_event_tx, now_rfc3339, parse_outcome};
use crate::storage::traits::{EventsReplay, StorageError};
use crate::types::{
    API_VERSION, EventEnvelope, FileSyncRecord, MessageRecord, RunError, RunRecord, ThreadInfo,
    ThreadSnapshot, ToolRecord,
};

impl SqliteStore {
    pub fn mark_interrupted_on_startup(&self) -> Result<Vec<EventEnvelope>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();

        let pending: Vec<(String, String, String)> = {
            let mut stmt = tx.prepare(
                "SELECT id, space_id, thread_id FROM runs WHERE status IN ('queued', 'running')",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            out
        };

        let mut emitted = Vec::new();
        for (run_id, space_id, thread_id) in pending {
            tx.execute(
                "UPDATE runs
                 SET status = 'interrupted',
                     outcome = 'interrupted',
                     error_code = 'server_restarted',
                     error_message = 'Server restarted while run was active',
                     finished_at = ?1
                 WHERE id = ?2",
                params![now, run_id],
            )?;

            let data = json!({
                "outcome": "interrupted",
                "error": {
                    "code": "server_restarted",
                    "message": "Server restarted while run was active"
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

    pub fn get_thread_snapshot(
        &self,
        space_id: &str,
        thread_id: &str,
    ) -> std::result::Result<ThreadSnapshot, StorageError> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let thread = conn
            .query_row(
                "SELECT id, space_id, agent_id, title, native_session_id, created_at, updated_at
                 FROM threads WHERE id = ?1 AND space_id = ?2",
                params![thread_id, space_id],
                |row| {
                    Ok(ThreadInfo {
                        id: row.get(0)?,
                        space_id: row.get(1)?,
                        agent_id: row.get(2)?,
                        title: row.get(3)?,
                        native_session_id: row.get(4)?,
                        created_at: row.get(5)?,
                        updated_at: row.get(6)?,
                    })
                },
            )
            .optional()?
            .ok_or(StorageError::ThreadNotFound)?;

        let next_cursor: i64 = conn.query_row(
            "SELECT next_cursor FROM spaces WHERE id = ?1",
            params![space_id],
            |row| row.get(0),
        )?;
        let cursor = (next_cursor - 1).max(0);

        let messages = {
            let mut stmt = conn.prepare(
                "SELECT id, space_id, thread_id, run_id, role, text, status, created_at, updated_at
                 FROM messages WHERE space_id = ?1 AND thread_id = ?2 ORDER BY created_at ASC, rowid ASC",
            )?;
            let rows = stmt.query_map(params![space_id, thread_id], |row| {
                Ok(MessageRecord {
                    id: row.get(0)?,
                    space_id: row.get(1)?,
                    thread_id: row.get(2)?,
                    run_id: row.get(3)?,
                    role: row.get(4)?,
                    text: row.get(5)?,
                    status: row.get(6)?,
                    created_at: row.get(7)?,
                    updated_at: row.get(8)?,
                })
            })?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };

        let runs = {
            let mut stmt = conn.prepare(
                "SELECT id, space_id, thread_id, agent_id, user_message_id, status, outcome,
                        error_code, error_message, input_tokens, output_tokens,
                        created_at, started_at, finished_at
                 FROM runs WHERE space_id = ?1 AND thread_id = ?2 ORDER BY created_at ASC, rowid ASC",
            )?;
            let rows = stmt.query_map(params![space_id, thread_id], |row| {
                let outcome_str: Option<String> = row.get(6)?;
                let error_code: Option<String> = row.get(7)?;
                let error_msg: Option<String> = row.get(8)?;
                Ok(RunRecord {
                    id: row.get(0)?,
                    space_id: row.get(1)?,
                    thread_id: row.get(2)?,
                    agent_id: row.get(3)?,
                    user_message_id: row.get(4)?,
                    status: row.get(5)?,
                    outcome: outcome_str.as_deref().and_then(parse_outcome),
                    error: match (error_code, error_msg) {
                        (Some(code), Some(message)) => Some(RunError { code, message }),
                        _ => None,
                    },
                    input_tokens: row.get::<_, Option<i64>>(9)?.map(|v| v as u64),
                    output_tokens: row.get::<_, Option<i64>>(10)?.map(|v| v as u64),
                    created_at: row.get(11)?,
                    started_at: row.get(12)?,
                    finished_at: row.get(13)?,
                })
            })?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };

        // Reconstruct tool call records from persisted events for this thread.
        let tools = {
            let mut stmt = conn.prepare(
                "SELECT run_id, kind, data_json FROM events
                 WHERE space_id = ?1 AND thread_id = ?2 AND kind IN ('tool.started', 'tool.finished')
                 ORDER BY cursor ASC",
            )?;
            let mut map: std::collections::BTreeMap<String, ToolRecord> =
                std::collections::BTreeMap::new();
            let mut order: Vec<String> = Vec::new();
            let rows = stmt.query_map(params![space_id, thread_id], |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?;
            for row in rows {
                let (run_id, kind, data_json) = row?;
                let val: serde_json::Value = serde_json::from_str(&data_json).unwrap_or_default();
                let Some(tool_call_id) = val.get("tool_call_id").and_then(|v| v.as_str()) else {
                    continue;
                };
                if kind == "tool.started" {
                    let rec = ToolRecord {
                        tool_call_id: tool_call_id.to_string(),
                        run_id: run_id.unwrap_or_default(),
                        name: val
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_string(),
                        status: "started".to_string(),
                        is_error: None,
                        summary: val
                            .get("summary")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_string(),
                    };
                    if !map.contains_key(tool_call_id) {
                        order.push(tool_call_id.to_string());
                    }
                    map.insert(tool_call_id.to_string(), rec);
                } else if kind == "tool.finished"
                    && let Some(rec) = map.get_mut(tool_call_id)
                {
                    rec.status = "finished".to_string();
                    rec.is_error = val.get("is_error").and_then(|v| v.as_bool());
                    if let Some(summary) = val.get("summary").and_then(|v| v.as_str()) {
                        rec.summary = summary.to_string();
                    }
                }
            }
            order
                .into_iter()
                .filter_map(|id| map.remove(&id))
                .collect::<Vec<_>>()
        };

        let file_syncs = {
            let mut stmt = conn.prepare(
                "SELECT run_id, data_json FROM events
                 WHERE space_id = ?1 AND thread_id = ?2 AND kind = 'agent_files.synced'
                 ORDER BY cursor ASC",
            )?;
            let rows = stmt.query_map(params![space_id, thread_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            let mut syncs = Vec::new();
            for row in rows {
                let (run_id, data_json) = row?;
                if let Ok(sync) = serde_json::from_str::<FileSyncRecord>(&data_json) {
                    syncs.push(FileSyncRecord { run_id, ..sync });
                }
            }
            syncs
        };

        Ok(ThreadSnapshot {
            v: API_VERSION,
            space_id: space_id.to_string(),
            cursor,
            thread,
            messages,
            runs,
            tools,
            file_syncs,
            context_summary: None,
        })
    }

    pub fn set_min_cursor_for_test(&self, space_id: &str, min_cursor: i64) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE spaces SET min_cursor = ?1 WHERE id = ?2",
            params![min_cursor, space_id],
        )?;
        Ok(())
    }

    pub fn get_events_after(&self, space_id: &str, after_cursor: i64) -> Result<EventsReplay> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let (next_cursor, min_cursor): (i64, i64) = conn.query_row(
            "SELECT next_cursor, min_cursor FROM spaces WHERE id = ?1",
            params![space_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let current_cursor = (next_cursor - 1).max(0);

        if after_cursor < min_cursor {
            return Ok(EventsReplay::Reset {
                reason: "cursor_expired".to_string(),
                current_cursor,
            });
        }
        if after_cursor > current_cursor {
            return Ok(EventsReplay::Reset {
                reason: "cursor_ahead".to_string(),
                current_cursor,
            });
        }

        let mut stmt = conn.prepare(
            "SELECT cursor, thread_id, run_id, kind, data_json
             FROM events
             WHERE space_id = ?1 AND cursor > ?2
             ORDER BY cursor ASC",
        )?;
        let rows = stmt.query_map(params![space_id, after_cursor], |row| {
            let data_json: String = row.get(4)?;
            let data: serde_json::Value =
                serde_json::from_str(&data_json).unwrap_or(serde_json::Value::Null);
            Ok(EventEnvelope {
                v: API_VERSION,
                space_id: space_id.to_string(),
                cursor: row.get(0)?,
                thread_id: row.get(1)?,
                run_id: row.get(2)?,
                kind: row.get(3)?,
                data,
            })
        })?;
        let events = rows.collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(EventsReplay::Events(events))
    }

    pub fn create_thread(&self, space_id: &str, agent_id: &str, title: &str) -> Result<ThreadInfo> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();

        let db_agent_id = ensure_agent_row(&tx, space_id, agent_id, agent_id, &now)?;

        let thread_id = format!("thread_{}", &Uuid::new_v4().simple().to_string()[..12]);
        let clean_title = if title.trim().is_empty() {
            "New conversation".to_string()
        } else {
            title.trim().to_string()
        };

        tx.execute(
            "INSERT INTO threads (id, space_id, agent_id, title, native_session_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, NULL, ?5, ?5)",
            params![thread_id, space_id, db_agent_id, clean_title, now],
        )?;
        tx.commit()?;

        Ok(ThreadInfo {
            id: thread_id,
            space_id: space_id.to_string(),
            agent_id: agent_id.to_string(),
            title: clean_title,
            native_session_id: None,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub fn list_threads(&self, space_id: &str) -> Result<Vec<ThreadInfo>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, space_id, agent_id, title, native_session_id, created_at, updated_at
             FROM threads WHERE space_id = ?1 ORDER BY updated_at DESC, id ASC",
        )?;
        let rows = stmt.query_map(params![space_id], |row| {
            let raw_agent: String = row.get(2)?;
            let clean_agent = raw_agent
                .strip_prefix(&format!("{space_id}:"))
                .unwrap_or(&raw_agent)
                .to_string();
            Ok(ThreadInfo {
                id: row.get(0)?,
                space_id: row.get(1)?,
                agent_id: clean_agent,
                title: row.get(3)?,
                native_session_id: row.get(4)?,
                created_at: row.get(5)?,
                updated_at: row.get(6)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }
}
