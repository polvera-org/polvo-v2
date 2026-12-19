use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;
use uuid::Uuid;

use super::traits::{
    AuthStore, CancelCommandResult, CredentialStore, EnqueueSendResult, EventsReplay, PolvoStore,
    SpaceStore, StorageBackend, StorageError, ThreadRunStore, UsageStore,
};
use crate::types::{
    API_VERSION, AgentInfo, CancelAck, EventEnvelope, MessageRecord, ProviderAccountInfo,
    RunError, RunOutcome, RunRecord, SendAck, ServiceCredentialInfo, SpaceGitAuthInfo, SpaceInfo,
    SpaceRecord, SpaceUsageSummaryResponse, ThreadInfo, ThreadSnapshot, ToolRecord, UsageRecord,
};

const MIGRATION_0001: &str = include_str!("../../migrations/sqlite/0001_init.sql");
const MIGRATION_0002: &str = include_str!("../../migrations/sqlite/0002_phase2_spaces.sql");
const MIGRATION_0003: &str = include_str!("../../migrations/sqlite/0003_phase4_runtime.sql");

impl From<rusqlite::Error> for StorageError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Other(value.into())
    }
}

#[derive(Clone)]
pub struct SqliteStore {
    conn: Arc<Mutex<Connection>>,
}

impl SqliteStore {
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent).context("failed to create db parent dir")?;
        }
        let conn = Connection::open(db_path).context("failed to open sqlite db")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(db_path, std::fs::Permissions::from_mode(0o600));
        }
        let storage = Self::from_connection(conn)?;
        Ok(storage)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().context("failed to open in-memory sqlite db")?;
        Self::from_connection(conn)
    }

    fn from_connection(conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )
        .context("failed to configure sqlite pragmas")?;

        let user_version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .context("failed to read PRAGMA user_version")?;

        if user_version < 1 {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(MIGRATION_0001)
                .context("failed to apply migration 0001_init.sql")?;
            tx.pragma_update(None, "user_version", 1)
                .context("failed to update PRAGMA user_version")?;
            tx.commit()?;
        }

        if user_version < 2 {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(MIGRATION_0002)
                .context("failed to apply migration 0002_phase2_spaces.sql")?;
            tx.pragma_update(None, "user_version", 2)
                .context("failed to update PRAGMA user_version to 2")?;
            tx.commit()?;
        }

        if user_version < 3 {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(MIGRATION_0003)
                .context("failed to apply migration 0003_phase4_runtime.sql")?;
            tx.pragma_update(None, "user_version", 3)
                .context("failed to update PRAGMA user_version to 3")?;
            tx.commit()?;
        }

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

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

    pub fn upsert_dev_space(
        &self,
        name: &str,
        project_dir: &str,
        readonly_dir: &str,
    ) -> Result<(SpaceInfo, String)> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();

        let existing_space: Option<String> = tx
            .query_row(
                "SELECT id FROM spaces WHERE name = ?1 LIMIT 1",
                params![name],
                |row| row.get(0),
            )
            .optional()?;

        let space_id = if let Some(id) = existing_space {
            tx.execute(
                "UPDATE spaces SET project_dir = ?1, readonly_dir = ?2 WHERE id = ?3",
                params![project_dir, readonly_dir, id],
            )?;
            id
        } else {
            let id = format!("space_{}", slugify(name));
            tx.execute(
                "INSERT INTO spaces (id, name, project_dir, readonly_dir, next_cursor, min_cursor, created_at)
                 VALUES (?1, ?2, ?3, ?4, 1, 0, ?5)",
                params![id, name, project_dir, readonly_dir, now],
            )?;
            id
        };

        let existing_agent: Option<String> = tx
            .query_row(
                "SELECT id FROM agents WHERE space_id = ?1 AND name = 'polvo' LIMIT 1",
                params![space_id],
                |row| row.get(0),
            )
            .optional()?;

        let agent_id = if let Some(id) = existing_agent {
            id
        } else {
            let id = format!("agent_{}_polvo", slugify(name));
            tx.execute(
                "INSERT INTO agents (id, space_id, name, created_at) VALUES (?1, ?2, 'polvo', ?3)",
                params![id, space_id, now],
            )?;
            id
        };

        let existing_thread: Option<String> = tx
            .query_row(
                "SELECT id FROM threads WHERE space_id = ?1 ORDER BY created_at ASC LIMIT 1",
                params![space_id],
                |row| row.get(0),
            )
            .optional()?;

        let thread_id = if let Some(id) = existing_thread {
            id
        } else {
            let id = format!("thread_{}_main", slugify(name));
            tx.execute(
                "INSERT INTO threads (id, space_id, agent_id, title, native_session_id, created_at, updated_at)
                 VALUES (?1, ?2, ?3, 'Main', NULL, ?4, ?4)",
                params![id, space_id, agent_id, now],
            )?;
            id
        };

        let space_info = load_space_info_tx(&tx, &space_id)?;
        tx.commit()?;
        Ok((space_info, thread_id))
    }

    pub fn list_spaces(&self) -> Result<Vec<SpaceInfo>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare("SELECT id FROM spaces ORDER BY created_at ASC, id ASC")?;
        let ids: Vec<String> = stmt
            .query_map([], |row| row.get(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let mut out = Vec::new();
        for id in ids {
            out.push(load_space_info_tx(&conn, &id)?);
        }
        Ok(out)
    }

    pub fn get_space(&self, space_id: &str) -> Result<Option<SpaceRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.query_row(
            "SELECT id, name, project_dir, readonly_dir, root_path, portable_id, main_agent_id,
                    default_model, is_clone, next_cursor, min_cursor, created_at
             FROM spaces WHERE id = ?1",
            params![space_id],
            |row| {
                Ok(SpaceRecord {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    project_dir: row.get(2)?,
                    readonly_dir: row.get(3)?,
                    root_path: row.get(4)?,
                    portable_id: row.get(5)?,
                    main_agent_id: row.get(6)?,
                    default_model: row.get(7)?,
                    is_clone: row.get::<_, i64>(8)? != 0,
                    next_cursor: row.get(9)?,
                    min_cursor: row.get(10)?,
                    created_at: row.get(11)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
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

        Ok(ThreadSnapshot {
            v: API_VERSION,
            space_id: space_id.to_string(),
            cursor,
            thread,
            messages,
            runs,
            tools,
        })
    }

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

    pub fn record_run_started(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: &str,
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
        space_id: &str,
        thread_id: &str,
        run_id: &str,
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
        space_id: &str,
        thread_id: &str,
        run_id: &str,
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
        space_id: &str,
        thread_id: &str,
        run_id: &str,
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
        space_id: &str,
        thread_id: &str,
        run_id: Option<&str>,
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
        space_id: &str,
        thread_id: &str,
        run_id: &str,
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
        space_id: &str,
        thread_id: &str,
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
        space_id: &str,
        thread_id: &str,
        run_id: &str,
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

    pub fn create_auth_session(&self, token_hash: &str, principal: &str) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "INSERT INTO auth_sessions (token_hash, principal, created_at) VALUES (?1, ?2, ?3)",
            params![token_hash, principal, now_rfc3339()],
        )?;
        Ok(())
    }

    pub fn lookup_auth_session(&self, token_hash: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.query_row(
            "SELECT principal FROM auth_sessions WHERE token_hash = ?1",
            params![token_hash],
            |row| row.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    // -----------------------------------------------------------------------
    // Phase 2: Git space registry (move vs clone), local project bindings, threads
    // -----------------------------------------------------------------------

    /// Register or open a Git-backed space by canonical `root_path` and `portable_id`.
    /// - Same `root_path` -> reopen existing local registration.
    /// - Different `root_path` with matching `portable_id`:
    ///   - If previous `root_path` no longer exists on disk -> MOVE (preserves local ID & bindings).
    ///   - If previous `root_path` still exists on disk -> CLONE (new local `space_id`, zero inherited bindings/chats).
    pub fn register_or_open_space(
        &self,
        root_path: &str,
        portable_id: &str,
        name: &str,
        main_agent_id: &str,
        default_model: &str,
    ) -> Result<(SpaceRecord, bool)> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();

        // 1. Exact root_path match -> reopen
        let by_root: Option<String> = tx
            .query_row(
                "SELECT id FROM spaces WHERE root_path = ?1 LIMIT 1",
                params![root_path],
                |row| row.get(0),
            )
            .optional()?;

        if let Some(id) = by_root {
            tx.execute(
                "UPDATE spaces SET name = ?1, portable_id = ?2, main_agent_id = ?3, default_model = ?4 WHERE id = ?5",
                params![name, portable_id, main_agent_id, default_model, id],
            )?;
            let rec = load_space_record_tx(&tx, &id)?;
            tx.commit()?;
            return Ok((rec, false));
        }

        // 2. Same portable_id at a different path -> move vs clone
        let existing_same_portable: Vec<(String, String)> = {
            let mut stmt = tx.prepare(
                "SELECT id, root_path FROM spaces WHERE portable_id = ?1 AND root_path != ''",
            )?;
            let rows = stmt.query_map(params![portable_id], |row| Ok((row.get(0)?, row.get(1)?)))?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };

        for (existing_id, old_root) in &existing_same_portable {
            if !Path::new(old_root).exists() {
                // Move detected: old path vanished, update root_path on existing local registration
                tx.execute(
                    "UPDATE spaces SET root_path = ?1, name = ?2, main_agent_id = ?3, default_model = ?4 WHERE id = ?5",
                    params![root_path, name, main_agent_id, default_model, existing_id],
                )?;
                let rec = load_space_record_tx(&tx, existing_id)?;
                tx.commit()?;
                return Ok((rec, false));
            }
        }

        let is_clone = !existing_same_portable.is_empty();
        let new_id = format!("space_{}", &Uuid::new_v4().simple().to_string()[..12]);
        let readonly_placeholder = format!("{root_path}/skills");
        tx.execute(
            "INSERT INTO spaces (id, name, project_dir, readonly_dir, root_path, portable_id, main_agent_id, default_model, is_clone, next_cursor, min_cursor, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 1, 0, ?10)",
            params![
                new_id,
                name,
                root_path,
                readonly_placeholder,
                root_path,
                portable_id,
                main_agent_id,
                default_model,
                if is_clone { 1 } else { 0 },
                now
            ],
        )?;

        let rec = load_space_record_tx(&tx, &new_id)?;
        tx.commit()?;
        Ok((rec, is_clone))
    }

    pub fn update_space_meta(
        &self,
        space_id: &str,
        name: &str,
        main_agent_id: &str,
        default_model: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE spaces SET name = ?1, main_agent_id = ?2, default_model = ?3 WHERE id = ?4",
            params![name, main_agent_id, default_model, space_id],
        )?;
        Ok(())
    }

    pub fn sync_space_agents(&self, space_id: &str, agents: &[(String, String)]) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();
        for (agent_id, agent_name) in agents {
            let exists: Option<String> = tx
                .query_row(
                    "SELECT id FROM agents WHERE id = ?1 AND space_id = ?2",
                    params![agent_id, space_id],
                    |row| row.get(0),
                )
                .optional()?;
            if exists.is_some() {
                tx.execute(
                    "UPDATE agents SET name = ?1 WHERE id = ?2 AND space_id = ?3",
                    params![agent_name, agent_id, space_id],
                )?;
            } else {
                // Use composite or space-local agent id if global PK collides across spaces
                let db_id = if tx
                    .query_row("SELECT id FROM agents WHERE id = ?1", params![agent_id], |r| r.get::<_, String>(0))
                    .optional()?
                    .is_some()
                {
                    format!("{space_id}:{agent_id}")
                } else {
                    agent_id.clone()
                };
                tx.execute(
                    "INSERT OR IGNORE INTO agents (id, space_id, name, created_at) VALUES (?1, ?2, ?3, ?4)",
                    params![db_id, space_id, agent_name, now],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn create_thread(
        &self,
        space_id: &str,
        agent_id: &str,
        title: &str,
    ) -> Result<ThreadInfo> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();

        // Resolve DB agent row (either exact agent_id or space_id:agent_id)
        let db_agent_id: String = tx
            .query_row(
                "SELECT id FROM agents WHERE space_id = ?1 AND (id = ?2 OR id = ?3) LIMIT 1",
                params![space_id, agent_id, format!("{space_id}:{agent_id}")],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or_else(|| {
                let id = format!("{space_id}:{agent_id}");
                let _ = tx.execute(
                    "INSERT OR IGNORE INTO agents (id, space_id, name, created_at) VALUES (?1, ?2, ?3, ?4)",
                    params![id, space_id, agent_id, now],
                );
                id
            });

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

    pub fn upsert_project_binding(
        &self,
        space_id: &str,
        project_id: &str,
        alias: &str,
        local_path: &str,
        kind: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let now = now_rfc3339();
        conn.execute(
            "INSERT INTO space_projects (space_id, project_id, alias, local_path, kind, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(space_id, project_id) DO UPDATE SET
               alias = excluded.alias,
               local_path = excluded.local_path,
               kind = excluded.kind",
            params![space_id, project_id, alias, local_path, kind, now],
        )?;
        Ok(())
    }

    pub fn list_project_bindings(
        &self,
        space_id: &str,
    ) -> Result<Vec<(String, String, String, String)>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT project_id, alias, local_path, kind FROM space_projects WHERE space_id = ?1 ORDER BY alias ASC",
        )?;
        let rows = stmt.query_map(params![space_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn delete_project_binding(&self, space_id: &str, project_id: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let deleted = conn.execute(
            "DELETE FROM space_projects WHERE space_id = ?1 AND project_id = ?2",
            params![space_id, project_id],
        )?;
        Ok(deleted > 0)
    }

    // -----------------------------------------------------------------------
    // Phase 4: Provider accounts, service credentials, space Git auth, usage dedupe
    // -----------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_provider_account(
        &self,
        provider: &str,
        alias: &str,
        encrypted_secret: &str,
        billing_space_id: Option<&str>,
        monthly_fee_cents: i64,
        currency: &str,
        billing_month: Option<&str>,
    ) -> Result<ProviderAccountInfo> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let now = now_rfc3339();
        let id = format!("acct_{}", &Uuid::new_v4().simple().to_string()[..12]);
        conn.execute(
            "INSERT INTO provider_accounts
                (id, provider, alias, encrypted_secret, billing_space_id, monthly_fee_cents, currency, billing_month, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)
             ON CONFLICT(provider, alias) DO UPDATE SET
                encrypted_secret = excluded.encrypted_secret,
                billing_space_id = excluded.billing_space_id,
                monthly_fee_cents = excluded.monthly_fee_cents,
                currency = excluded.currency,
                billing_month = excluded.billing_month,
                updated_at = excluded.updated_at",
            params![
                id,
                provider,
                alias,
                encrypted_secret,
                billing_space_id,
                monthly_fee_cents,
                currency,
                billing_month,
                now
            ],
        )?;
        conn.query_row(
            "SELECT id, provider, alias, billing_space_id, monthly_fee_cents, currency, billing_month, created_at, updated_at
             FROM provider_accounts WHERE provider = ?1 AND alias = ?2",
            params![provider, alias],
            |row| {
                Ok(ProviderAccountInfo {
                    id: row.get(0)?,
                    provider: row.get(1)?,
                    alias: row.get(2)?,
                    billing_space_id: row.get(3)?,
                    monthly_fee_cents: row.get(4)?,
                    currency: row.get(5)?,
                    billing_month: row.get(6)?,
                    created_at: row.get(7)?,
                    updated_at: row.get(8)?,
                })
            },
        )
        .map_err(Into::into)
    }

    pub fn list_provider_accounts(&self) -> Result<Vec<ProviderAccountInfo>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, provider, alias, billing_space_id, monthly_fee_cents, currency, billing_month, created_at, updated_at
             FROM provider_accounts ORDER BY provider ASC, alias ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ProviderAccountInfo {
                id: row.get(0)?,
                provider: row.get(1)?,
                alias: row.get(2)?,
                billing_space_id: row.get(3)?,
                monthly_fee_cents: row.get(4)?,
                currency: row.get(5)?,
                billing_month: row.get(6)?,
                created_at: row.get(7)?,
                updated_at: row.get(8)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn delete_provider_account(&self, id: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let n = conn.execute("DELETE FROM provider_accounts WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }

    pub fn upsert_service_credential(
        &self,
        space_id: &str,
        alias: &str,
        upstream_origin: &str,
        scheme: &str,
        header_name: &str,
        encrypted_secret: &str,
    ) -> Result<ServiceCredentialInfo> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let now = now_rfc3339();
        let id = format!("svc_{}", &Uuid::new_v4().simple().to_string()[..12]);
        conn.execute(
            "INSERT INTO service_credentials
                (id, space_id, alias, upstream_origin, scheme, header_name, encrypted_secret, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)
             ON CONFLICT(space_id, alias) DO UPDATE SET
                upstream_origin = excluded.upstream_origin,
                scheme = excluded.scheme,
                header_name = excluded.header_name,
                encrypted_secret = excluded.encrypted_secret,
                updated_at = excluded.updated_at",
            params![id, space_id, alias, upstream_origin, scheme, header_name, encrypted_secret, now],
        )?;
        conn.query_row(
            "SELECT id, space_id, alias, upstream_origin, scheme, header_name, created_at, updated_at
             FROM service_credentials WHERE space_id = ?1 AND alias = ?2",
            params![space_id, alias],
            |row| {
                Ok(ServiceCredentialInfo {
                    id: row.get(0)?,
                    space_id: row.get(1)?,
                    alias: row.get(2)?,
                    upstream_origin: row.get(3)?,
                    scheme: row.get(4)?,
                    header_name: row.get(5)?,
                    created_at: row.get(6)?,
                    updated_at: row.get(7)?,
                })
            },
        )
        .map_err(Into::into)
    }

    pub fn list_service_credentials(&self, space_id: &str) -> Result<Vec<ServiceCredentialInfo>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, space_id, alias, upstream_origin, scheme, header_name, created_at, updated_at
             FROM service_credentials WHERE space_id = ?1 ORDER BY alias ASC",
        )?;
        let rows = stmt.query_map(params![space_id], |row| {
            Ok(ServiceCredentialInfo {
                id: row.get(0)?,
                space_id: row.get(1)?,
                alias: row.get(2)?,
                upstream_origin: row.get(3)?,
                scheme: row.get(4)?,
                header_name: row.get(5)?,
                created_at: row.get(6)?,
                updated_at: row.get(7)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn delete_service_credential(&self, space_id: &str, id: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let alias: Option<String> = conn
            .query_row(
                "SELECT alias FROM service_credentials WHERE space_id = ?1 AND id = ?2",
                params![space_id, id],
                |row| row.get(0),
            )
            .optional()?;
        if alias.is_some() {
            conn.execute(
                "DELETE FROM service_credentials WHERE space_id = ?1 AND id = ?2",
                params![space_id, id],
            )?;
        }
        Ok(alias)
    }

    pub fn upsert_space_git_auth(
        &self,
        space_id: &str,
        provider_host: &str,
        username: &str,
        encrypted_token: &str,
    ) -> Result<SpaceGitAuthInfo> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let now = now_rfc3339();
        conn.execute(
            "INSERT INTO space_git_auth (space_id, provider_host, username, encrypted_token, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)
             ON CONFLICT(space_id) DO UPDATE SET
                provider_host = excluded.provider_host,
                username = excluded.username,
                encrypted_token = excluded.encrypted_token,
                updated_at = excluded.updated_at",
            params![space_id, provider_host, username, encrypted_token, now],
        )?;
        Ok(SpaceGitAuthInfo {
            space_id: space_id.to_string(),
            connected: true,
            provider_host: Some(provider_host.to_string()),
            username: Some(username.to_string()),
            updated_at: Some(now),
        })
    }

    pub fn get_space_git_auth(&self, space_id: &str) -> Result<SpaceGitAuthInfo> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let row: Option<(String, String, String)> = conn
            .query_row(
                "SELECT provider_host, username, updated_at FROM space_git_auth WHERE space_id = ?1",
                params![space_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        match row {
            Some((host, user, updated)) => Ok(SpaceGitAuthInfo {
                space_id: space_id.to_string(),
                connected: true,
                provider_host: Some(host),
                username: Some(user),
                updated_at: Some(updated),
            }),
            None => Ok(SpaceGitAuthInfo {
                space_id: space_id.to_string(),
                connected: false,
                provider_host: None,
                username: None,
                updated_at: None,
            }),
        }
    }

    pub fn delete_space_git_auth(&self, space_id: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let n = conn.execute(
            "DELETE FROM space_git_auth WHERE space_id = ?1",
            params![space_id],
        )?;
        Ok(n > 0)
    }

    /// Insert a billing-deduplicated usage record. Returns `true` if newly inserted, `false` if deduped.
    pub fn record_usage_deduped(&self, rec: &UsageRecord) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let inserted = conn.execute(
            "INSERT OR IGNORE INTO usage_records
                (dedupe_key, space_id, agent_id, thread_id, run_id, provider, account_alias, served_model,
                 input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, cost_nanousd, cost_provenance, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                rec.dedupe_key,
                rec.space_id,
                rec.agent_id,
                rec.thread_id,
                rec.run_id,
                rec.provider,
                rec.account_alias,
                rec.served_model,
                rec.input_tokens as i64,
                rec.output_tokens as i64,
                rec.cache_read_tokens as i64,
                rec.cache_write_tokens as i64,
                rec.cost_nanousd,
                rec.cost_provenance,
                rec.created_at
            ],
        )?;
        Ok(inserted > 0)
    }

    pub fn get_space_usage_summary(&self, space_id: &str) -> Result<SpaceUsageSummaryResponse> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT dedupe_key, space_id, agent_id, thread_id, run_id, provider, account_alias, served_model,
                    input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, cost_nanousd, cost_provenance, created_at
             FROM usage_records WHERE space_id = ?1 ORDER BY created_at DESC LIMIT 200",
        )?;
        let rows = stmt.query_map(params![space_id], |row| {
            Ok(UsageRecord {
                dedupe_key: row.get(0)?,
                space_id: row.get(1)?,
                agent_id: row.get(2)?,
                thread_id: row.get(3)?,
                run_id: row.get(4)?,
                provider: row.get(5)?,
                account_alias: row.get(6)?,
                served_model: row.get(7)?,
                input_tokens: row.get::<_, i64>(8)? as u64,
                output_tokens: row.get::<_, i64>(9)? as u64,
                cache_read_tokens: row.get::<_, i64>(10)? as u64,
                cache_write_tokens: row.get::<_, i64>(11)? as u64,
                cost_nanousd: row.get(12)?,
                cost_provenance: row.get(13)?,
                created_at: row.get(14)?,
            })
        })?;
        let records = rows.collect::<std::result::Result<Vec<_>, _>>()?;

        let (total_in, total_out, total_cost): (i64, i64, i64) = conn.query_row(
            "SELECT COALESCE(SUM(input_tokens), 0), COALESCE(SUM(output_tokens), 0),
                    COALESCE(SUM(CASE WHEN cost_provenance = 'reported' THEN COALESCE(cost_nanousd, 0) ELSE 0 END), 0)
             FROM usage_records WHERE space_id = ?1",
            params![space_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;

        let monthly_subscription_cents: i64 = conn.query_row(
            "SELECT COALESCE(SUM(monthly_fee_cents), 0) FROM provider_accounts WHERE billing_space_id = ?1",
            params![space_id],
            |r| r.get(0),
        )?;

        let active_runs: i64 = conn.query_row(
            "SELECT COUNT(*) FROM runs WHERE space_id = ?1 AND status IN ('queued', 'running')",
            params![space_id],
            |r| r.get(0),
        )?;

        Ok(SpaceUsageSummaryResponse {
            v: API_VERSION,
            space_id: space_id.to_string(),
            total_input_tokens: total_in as u64,
            total_output_tokens: total_out as u64,
            total_reported_cost_nanousd: total_cost,
            monthly_subscription_cents,
            active_runs: active_runs as usize,
            records,
        })
    }
}

impl SpaceStore for SqliteStore {
    fn upsert_dev_space(
        &self,
        name: &str,
        project_dir: &str,
        readonly_dir: &str,
    ) -> Result<(SpaceInfo, String)> {
        SqliteStore::upsert_dev_space(self, name, project_dir, readonly_dir)
    }

    fn list_spaces(&self) -> Result<Vec<SpaceInfo>> {
        SqliteStore::list_spaces(self)
    }

    fn get_space(&self, space_id: &str) -> Result<Option<SpaceRecord>> {
        SqliteStore::get_space(self, space_id)
    }

    fn register_or_open_space(
        &self,
        root_path: &str,
        portable_id: &str,
        name: &str,
        main_agent_id: &str,
        default_model: &str,
    ) -> Result<(SpaceRecord, bool)> {
        SqliteStore::register_or_open_space(
            self,
            root_path,
            portable_id,
            name,
            main_agent_id,
            default_model,
        )
    }

    fn update_space_meta(
        &self,
        space_id: &str,
        name: &str,
        main_agent_id: &str,
        default_model: &str,
    ) -> Result<()> {
        SqliteStore::update_space_meta(self, space_id, name, main_agent_id, default_model)
    }

    fn sync_space_agents(&self, space_id: &str, agents: &[(String, String)]) -> Result<()> {
        SqliteStore::sync_space_agents(self, space_id, agents)
    }

    fn upsert_project_binding(
        &self,
        space_id: &str,
        project_id: &str,
        alias: &str,
        local_path: &str,
        kind: &str,
    ) -> Result<()> {
        SqliteStore::upsert_project_binding(self, space_id, project_id, alias, local_path, kind)
    }

    fn list_project_bindings(
        &self,
        space_id: &str,
    ) -> Result<Vec<(String, String, String, String)>> {
        SqliteStore::list_project_bindings(self, space_id)
    }

    fn delete_project_binding(&self, space_id: &str, project_id: &str) -> Result<bool> {
        SqliteStore::delete_project_binding(self, space_id, project_id)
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

    fn create_thread(
        &self,
        space_id: &str,
        agent_id: &str,
        title: &str,
    ) -> Result<ThreadInfo> {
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
        SqliteStore::enqueue_send(self, space_id, caller_id, request_id, thread_id, text, payload_hash)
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
        SqliteStore::record_run_usage(self, space_id, thread_id, run_id, input_tokens, output_tokens)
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

impl AuthStore for SqliteStore {
    fn create_auth_session(&self, token_hash: &str, principal: &str) -> Result<()> {
        SqliteStore::create_auth_session(self, token_hash, principal)
    }

    fn lookup_auth_session(&self, token_hash: &str) -> Result<Option<String>> {
        SqliteStore::lookup_auth_session(self, token_hash)
    }
}

impl CredentialStore for SqliteStore {
    fn upsert_provider_account(
        &self,
        provider: &str,
        alias: &str,
        encrypted_secret: &str,
        billing_space_id: Option<&str>,
        monthly_fee_cents: i64,
        currency: &str,
        billing_month: Option<&str>,
    ) -> Result<ProviderAccountInfo> {
        SqliteStore::upsert_provider_account(
            self,
            provider,
            alias,
            encrypted_secret,
            billing_space_id,
            monthly_fee_cents,
            currency,
            billing_month,
        )
    }

    fn list_provider_accounts(&self) -> Result<Vec<ProviderAccountInfo>> {
        SqliteStore::list_provider_accounts(self)
    }

    fn delete_provider_account(&self, id: &str) -> Result<bool> {
        SqliteStore::delete_provider_account(self, id)
    }

    fn upsert_service_credential(
        &self,
        space_id: &str,
        alias: &str,
        upstream_origin: &str,
        scheme: &str,
        header_name: &str,
        encrypted_secret: &str,
    ) -> Result<ServiceCredentialInfo> {
        SqliteStore::upsert_service_credential(
            self,
            space_id,
            alias,
            upstream_origin,
            scheme,
            header_name,
            encrypted_secret,
        )
    }

    fn list_service_credentials(&self, space_id: &str) -> Result<Vec<ServiceCredentialInfo>> {
        SqliteStore::list_service_credentials(self, space_id)
    }

    fn delete_service_credential(&self, space_id: &str, id: &str) -> Result<Option<String>> {
        SqliteStore::delete_service_credential(self, space_id, id)
    }

    fn upsert_space_git_auth(
        &self,
        space_id: &str,
        provider_host: &str,
        username: &str,
        encrypted_token: &str,
    ) -> Result<SpaceGitAuthInfo> {
        SqliteStore::upsert_space_git_auth(
            self,
            space_id,
            provider_host,
            username,
            encrypted_token,
        )
    }

    fn get_space_git_auth(&self, space_id: &str) -> Result<SpaceGitAuthInfo> {
        SqliteStore::get_space_git_auth(self, space_id)
    }

    fn delete_space_git_auth(&self, space_id: &str) -> Result<bool> {
        SqliteStore::delete_space_git_auth(self, space_id)
    }
}

impl UsageStore for SqliteStore {
    fn record_usage_deduped(&self, rec: &UsageRecord) -> Result<bool> {
        SqliteStore::record_usage_deduped(self, rec)
    }

    fn get_space_usage_summary(&self, space_id: &str) -> Result<SpaceUsageSummaryResponse> {
        SqliteStore::get_space_usage_summary(self, space_id)
    }
}

impl PolvoStore for SqliteStore {
    fn backend(&self) -> StorageBackend {
        StorageBackend::Sqlite
    }
}

fn load_space_record_tx(conn: &Connection, space_id: &str) -> Result<SpaceRecord> {
    conn.query_row(
        "SELECT id, name, project_dir, readonly_dir, root_path, portable_id, main_agent_id,
                default_model, is_clone, next_cursor, min_cursor, created_at
         FROM spaces WHERE id = ?1",
        params![space_id],
        |row| {
            Ok(SpaceRecord {
                id: row.get(0)?,
                name: row.get(1)?,
                project_dir: row.get(2)?,
                readonly_dir: row.get(3)?,
                root_path: row.get(4)?,
                portable_id: row.get(5)?,
                main_agent_id: row.get(6)?,
                default_model: row.get(7)?,
                is_clone: row.get::<_, i64>(8)? != 0,
                next_cursor: row.get(9)?,
                min_cursor: row.get(10)?,
                created_at: row.get(11)?,
            })
        },
    )
    .map_err(Into::into)
}

fn insert_event_tx(
    conn: &Connection,
    space_id: &str,
    thread_id: &str,
    run_id: Option<&str>,
    kind: &str,
    data: &serde_json::Value,
    now: &str,
) -> Result<EventEnvelope> {
    let cursor: i64 = conn.query_row(
        "SELECT next_cursor FROM spaces WHERE id = ?1",
        params![space_id],
        |row| row.get(0),
    )?;
    conn.execute(
        "UPDATE spaces SET next_cursor = ?1 WHERE id = ?2",
        params![cursor + 1, space_id],
    )?;
    let data_json = serde_json::to_string(data)?;
    conn.execute(
        "INSERT INTO events (space_id, cursor, thread_id, run_id, kind, data_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![space_id, cursor, thread_id, run_id, kind, data_json, now],
    )?;
    Ok(EventEnvelope {
        v: API_VERSION,
        space_id: space_id.to_string(),
        cursor,
        thread_id: thread_id.to_string(),
        run_id: run_id.map(str::to_string),
        kind: kind.to_string(),
        data: data.clone(),
    })
}

fn load_space_info_tx(conn: &Connection, space_id: &str) -> Result<SpaceInfo> {
    let (id, name): (String, String) = conn.query_row(
        "SELECT id, name FROM spaces WHERE id = ?1",
        params![space_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;

    let agents = {
        let mut stmt =
            conn.prepare("SELECT id, space_id, name FROM agents WHERE space_id = ?1 ORDER BY id")?;
        let rows = stmt.query_map(params![space_id], |row| {
            Ok(AgentInfo {
                id: row.get(0)?,
                space_id: row.get(1)?,
                name: row.get(2)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()?
    };

    let threads = {
        let mut stmt = conn.prepare(
            "SELECT id, space_id, agent_id, title, native_session_id, created_at, updated_at
             FROM threads WHERE space_id = ?1 ORDER BY created_at ASC, id ASC",
        )?;
        let rows = stmt.query_map(params![space_id], |row| {
            Ok(ThreadInfo {
                id: row.get(0)?,
                space_id: row.get(1)?,
                agent_id: row.get(2)?,
                title: row.get(3)?,
                native_session_id: row.get(4)?,
                created_at: row.get(5)?,
                updated_at: row.get(6)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()?
    };

    Ok(SpaceInfo {
        id,
        name,
        agents,
        threads,
    })
}

fn outcome_to_str(outcome: &RunOutcome) -> &'static str {
    match outcome {
        RunOutcome::Succeeded => "succeeded",
        RunOutcome::Failed => "failed",
        RunOutcome::Cancelled => "cancelled",
        RunOutcome::Interrupted => "interrupted",
        RunOutcome::SandboxLost => "sandbox_lost",
    }
}

fn parse_outcome(s: &str) -> Option<RunOutcome> {
    match s {
        "succeeded" => Some(RunOutcome::Succeeded),
        "failed" => Some(RunOutcome::Failed),
        "cancelled" => Some(RunOutcome::Cancelled),
        "interrupted" => Some(RunOutcome::Interrupted),
        "sandbox_lost" => Some(RunOutcome::SandboxLost),
        _ => None,
    }
}

fn slugify(input: &str) -> String {
    let mut out = String::new();
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_matches('_').to_string()
}

fn now_rfc3339() -> String {
    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}
