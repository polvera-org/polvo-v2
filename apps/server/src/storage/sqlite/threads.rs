use std::collections::HashMap;

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;
use uuid::Uuid;

use super::{STARTED_BY_A_TEAMMATE, Storage, ensure_agent_row, insert_event_tx, now_rfc3339};
use crate::storage::StorageError;
use crate::types::{
    API_VERSION, AgentId, EventEnvelope, FileSyncRecord, MessageRecord, RunError, RunId,
    RunOutcome, RunRecord, SpaceId, ThreadId, ThreadInfo, ThreadSnapshot, ToolRecord,
};

/// How many messages a chat loads at a time.
const PAGE: i64 = 10;

/// Which messages of a thread to read.
pub enum Messages {
    All,
    /// The last ones.
    Newest,
    /// The last ones before the message with this id.
    Before(String),
    /// The message with this id and all after it. The last ones if it is gone.
    From(String),
}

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
                "outcome": RunOutcome::Interrupted,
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

    /// The whole thread.
    pub fn get_thread_snapshot(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
    ) -> std::result::Result<ThreadSnapshot, StorageError> {
        self.get_thread_messages(space_id, thread_id, Messages::All)
    }

    /// Some messages of a thread, oldest first, with what happened in their time: a run that had
    /// not ended before the first of them, and a tool call or file result that started at or after
    /// it. What is older comes with the messages before these, so every piece is in one answer
    /// only, except a run that lasts through several.
    pub fn get_thread_messages(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        which: Messages,
    ) -> std::result::Result<ThreadSnapshot, StorageError> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        // One state of the database for all the queries, so `cursor` fits what they read.
        let conn = conn.unchecked_transaction()?;
        let thread = conn
            .query_row(
                &format!(
                    "SELECT id, space_id, agent_id, title, native_session_id, created_at, updated_at,
                            {STARTED_BY_A_TEAMMATE}
                     FROM threads WHERE id = ?1 AND space_id = ?2"
                ),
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
                        delegated: row.get(7)?,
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

        // Messages are in the order of their time, and those of one time in the order they were
        // saved. A place in that order is a time and a row.
        let place = |id: &str| {
            conn.query_row(
                "SELECT created_at, rowid FROM messages
                 WHERE id = ?1 AND space_id = ?2 AND thread_id = ?3",
                params![id, space_id, thread_id],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
            )
            .optional()
        };
        let (first, end, count) = match &which {
            Messages::All => (None, None, -1),
            Messages::Newest => (None, None, PAGE),
            // A message that is gone has nothing before it.
            Messages::Before(id) => (None, Some(place(id)?.unwrap_or_default()), PAGE),
            Messages::From(id) => match place(id)? {
                Some(first) => (Some(first), None, -1),
                None => (None, None, PAGE),
            },
        };
        let (first_at, first_row) = first.unzip();
        let (end_at, end_row) = end.unzip();

        let mut messages = {
            let mut stmt = conn.prepare(
                "SELECT id, space_id, thread_id, run_id, role, text, status, created_at, updated_at,
                        from_thread_id, step_outcome, rowid
                 FROM messages WHERE space_id = ?1 AND thread_id = ?2
                   AND (?3 IS NULL OR (created_at, rowid) >= (?3, ?4))
                   AND (?5 IS NULL OR (created_at, rowid) < (?5, ?6))
                 ORDER BY created_at DESC, rowid DESC LIMIT ?7",
            )?;
            let rows = stmt.query_map(
                params![
                    space_id, thread_id, first_at, first_row, end_at, end_row, count
                ],
                |row| {
                    let message = MessageRecord {
                        id: row.get(0)?,
                        space_id: row.get(1)?,
                        thread_id: row.get(2)?,
                        run_id: row.get(3)?,
                        role: row.get(4)?,
                        text: row.get(5)?,
                        status: row.get(6)?,
                        created_at: row.get(7)?,
                        updated_at: row.get(8)?,
                        from_thread_id: row.get(9)?,
                        step_outcome: row.get(10)?,
                    };
                    Ok((message, row.get::<_, i64>(11)?))
                },
            )?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };
        messages.reverse();
        let has_older = match messages.first() {
            Some((oldest, row)) => conn.query_row(
                "SELECT EXISTS (SELECT 1 FROM messages WHERE space_id = ?1 AND thread_id = ?2
                                AND (created_at, rowid) < (?3, ?4))",
                params![space_id, thread_id, oldest.created_at, row],
                |row| row.get(0),
            )?,
            None => false,
        };
        let messages: Vec<MessageRecord> =
            messages.into_iter().map(|(message, _)| message).collect();
        // The time these messages cover. The oldest ones also cover all that was before them.
        let since = messages
            .first()
            .filter(|_| has_older)
            .map(|m| m.created_at.clone());
        let until = end_at;

        let runs = {
            let mut stmt = conn.prepare(
                "SELECT id, space_id, thread_id, agent_id, user_message_id, status, outcome,
                        error_code, error_message, input_tokens, output_tokens,
                        created_at, started_at, finished_at
                 FROM runs WHERE space_id = ?1 AND thread_id = ?2
                   AND (?3 IS NULL OR finished_at IS NULL OR finished_at >= ?3)
                   AND (?4 IS NULL OR created_at < ?4)
                 ORDER BY created_at ASC, rowid ASC",
            )?;
            let rows = stmt.query_map(params![space_id, thread_id, since, until], |row| {
                let error_code: Option<String> = row.get(7)?;
                let error_msg: Option<String> = row.get(8)?;
                Ok(RunRecord {
                    id: row.get(0)?,
                    space_id: row.get(1)?,
                    thread_id: row.get(2)?,
                    agent_id: row.get(3)?,
                    user_message_id: row.get(4)?,
                    status: row.get(5)?,
                    outcome: row.get(6)?,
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

        // The tool calls, in the order they started. A call can end after the time these messages
        // cover, so the events are read to the end of the runs that started in it.
        let mut tools = {
            let mut stmt = conn.prepare(
                "SELECT run_id, kind, data_json, created_at FROM events
                 WHERE space_id = ?1 AND thread_id = ?2 AND kind IN ('tool.started', 'tool.finished')
                   AND (?3 IS NULL OR created_at >= ?3)
                   AND (?4 IS NULL OR run_id IS NULL OR run_id IN (
                        SELECT id FROM runs
                        WHERE space_id = ?1 AND thread_id = ?2 AND created_at < ?4))
                 ORDER BY cursor ASC",
            )?;
            let rows = stmt.query_map(params![space_id, thread_id, since, until], |row| {
                Ok((
                    row.get::<_, Option<RunId>>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })?;
            let mut tools: Vec<ToolRecord> = Vec::new();
            let mut places: HashMap<String, usize> = HashMap::new();
            for row in rows {
                let (run_id, kind, data_json, at) = row?;
                let mut data: serde_json::Value =
                    serde_json::from_str(&data_json).unwrap_or_default();
                let Some(id) = data["tool_call_id"].as_str().map(ToOwned::to_owned) else {
                    continue;
                };
                let known = places.get(&id).map(|place| &mut tools[*place]);
                match (kind.as_str(), known) {
                    // The rest of an input can arrive after the call started.
                    ("tool.started", Some(tool)) => tool.input = data["input"].take(),
                    ("tool.started", None) => {
                        places.insert(id.clone(), tools.len());
                        tools.push(ToolRecord {
                            tool_call_id: id,
                            run_id: run_id.unwrap_or_default(),
                            name: data["name"].as_str().unwrap_or_default().to_string(),
                            input: data["input"].take(),
                            output: None,
                            is_error: None,
                            images: Vec::new(),
                            started_at: at,
                            finished_at: None,
                        });
                    }
                    (_, Some(tool)) => {
                        tool.output = data["output"].as_str().map(ToOwned::to_owned);
                        tool.is_error = data["is_error"].as_bool();
                        tool.images =
                            serde_json::from_value(data["images"].take()).unwrap_or_default();
                        tool.finished_at = Some(at);
                    }
                    (_, None) => {}
                }
            }
            tools
        };
        if let Some(until) = &until {
            tools.retain(|tool| tool.started_at < *until);
        }

        let file_syncs = {
            let mut stmt = conn.prepare(
                "SELECT run_id, data_json FROM events
                 WHERE space_id = ?1 AND thread_id = ?2 AND kind = 'agent_files.synced'
                   AND (?3 IS NULL OR created_at >= ?3) AND (?4 IS NULL OR created_at < ?4)
                 ORDER BY cursor ASC",
            )?;
            let rows = stmt.query_map(params![space_id, thread_id, since, until], |row| {
                Ok((row.get::<_, RunId>(0)?, row.get::<_, String>(1)?))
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
            space_id: space_id.clone(),
            cursor,
            thread,
            messages,
            has_older,
            runs,
            tools,
            file_syncs,
            context_summary: None,
        })
    }

    pub fn clear_agent_native_sessions(
        &self,
        space_id: &SpaceId,
        agent_id: &AgentId,
    ) -> Result<()> {
        for thread in self.list_threads(space_id)? {
            if thread.agent_id == *agent_id {
                self.update_native_session_id(space_id, &thread.id, "")?;
            }
        }
        Ok(())
    }

    pub fn create_thread(
        &self,
        space_id: &SpaceId,
        agent_id: &AgentId,
        title: &str,
    ) -> Result<ThreadInfo> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();
        let db_agent_id = ensure_agent_row(&tx, space_id, agent_id, agent_id.as_str(), &now)?;
        let thread = insert_thread(&tx, space_id, agent_id, &db_agent_id, title, now)?;
        tx.commit()?;
        Ok(thread)
    }

    /// The agent's main chat, the one titled "Main". It is made when the agent has none, so
    /// asking twice, from two windows or two devices, gives the same chat.
    pub fn main_thread(&self, space_id: &SpaceId, agent_id: &AgentId) -> Result<ThreadInfo> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();
        let db_agent_id = ensure_agent_row(&tx, space_id, agent_id, agent_id.as_str(), &now)?;
        // The oldest, when a space already has two.
        let existing = tx
            .query_row(
                &format!(
                    "SELECT id, title, native_session_id, created_at, updated_at,
                            {STARTED_BY_A_TEAMMATE}
                     FROM threads WHERE space_id = ?1 AND agent_id = ?2 AND title = 'Main'
                     ORDER BY created_at ASC, id ASC LIMIT 1"
                ),
                params![space_id, db_agent_id],
                |row| {
                    Ok(ThreadInfo {
                        id: row.get(0)?,
                        space_id: space_id.clone(),
                        agent_id: agent_id.clone(),
                        title: row.get(1)?,
                        native_session_id: row.get(2)?,
                        created_at: row.get(3)?,
                        updated_at: row.get(4)?,
                        delegated: row.get(5)?,
                    })
                },
            )
            .optional()?;
        if let Some(thread) = existing {
            return Ok(thread);
        }
        let thread = insert_thread(&tx, space_id, agent_id, &db_agent_id, "Main", now)?;
        tx.commit()?;
        Ok(thread)
    }

    /// Deletes a chat with its messages, runs and events. The main chat of an agent and a chat
    /// with a turn that has not ended stay.
    pub fn delete_thread(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
    ) -> std::result::Result<(), StorageError> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let title: String = tx
            .query_row(
                "SELECT title FROM threads WHERE id = ?1 AND space_id = ?2",
                params![thread_id, space_id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(StorageError::ThreadNotFound)?;
        if title == "Main" {
            return Err(StorageError::MainChat);
        }
        let active_run: Option<RunId> = tx
            .query_row(
                "SELECT id FROM runs
                 WHERE space_id = ?1 AND thread_id = ?2 AND status IN ('queued', 'starting', 'running')
                 LIMIT 1",
                params![space_id, thread_id],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(run_id) = active_run {
            return Err(StorageError::RunActive { run_id });
        }
        tx.execute(
            "DELETE FROM events WHERE space_id = ?1 AND thread_id = ?2",
            params![space_id, thread_id],
        )?;
        // Messages and runs go with the thread.
        tx.execute(
            "DELETE FROM threads WHERE space_id = ?1 AND id = ?2",
            params![space_id, thread_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_threads(&self, space_id: &SpaceId) -> Result<Vec<ThreadInfo>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(&format!(
            "SELECT id, space_id, agent_id, title, native_session_id, created_at, updated_at,
                    {STARTED_BY_A_TEAMMATE}
             FROM threads WHERE space_id = ?1 ORDER BY updated_at DESC, id ASC"
        ))?;
        let rows = stmt.query_map(params![space_id], |row| {
            Ok(ThreadInfo {
                id: row.get(0)?,
                space_id: row.get(1)?,
                agent_id: row.get::<_, AgentId>(2)?.without_space(space_id),
                title: row.get(3)?,
                native_session_id: row.get(4)?,
                created_at: row.get(5)?,
                updated_at: row.get(6)?,
                delegated: row.get(7)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }
}

fn insert_thread(
    conn: &Connection,
    space_id: &SpaceId,
    agent_id: &AgentId,
    db_agent_id: &AgentId,
    title: &str,
    now: String,
) -> Result<ThreadInfo> {
    let thread_id: ThreadId =
        format!("thread_{}", &Uuid::new_v4().simple().to_string()[..12]).into();
    let clean_title = if title.trim().is_empty() {
        "New conversation".to_string()
    } else {
        title.trim().to_string()
    };
    conn.execute(
        "INSERT INTO threads (id, space_id, agent_id, title, native_session_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, NULL, ?5, ?5)",
        params![thread_id, space_id, db_agent_id, clean_title, now],
    )?;
    Ok(ThreadInfo {
        id: thread_id,
        space_id: space_id.clone(),
        agent_id: agent_id.clone(),
        title: clean_title,
        native_session_id: None,
        created_at: now.clone(),
        updated_at: now,
        delegated: false,
    })
}
