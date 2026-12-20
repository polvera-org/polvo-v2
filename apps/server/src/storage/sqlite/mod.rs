mod credentials;
mod messages;
#[cfg(test)]
mod migration_name;
mod migrations;
mod plans;
mod plans_claim;
mod plans_control;
mod plans_finish;
mod plans_resume;
mod plans_revise;
pub mod profiles;
mod proposal_notices;
mod proposals;
mod runs;
mod spaces;
mod threads;
mod usage;
mod usage_summary;

use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};

use crate::storage::traits::{PolvoStore, StorageBackend, StorageError};
use crate::types::{
    API_VERSION, AgentInfo, EventEnvelope, RunOutcome, SpaceInfo, SpaceRecord, ThreadInfo,
};

impl From<rusqlite::Error> for StorageError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Other(value.into())
    }
}

#[derive(Clone)]
pub struct SqliteStore {
    pub(super) conn: Arc<Mutex<Connection>>,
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

        migrations::apply_missing(&conn, migrations::MIGRATIONS)?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }
}

impl PolvoStore for SqliteStore {
    fn backend(&self) -> StorageBackend {
        StorageBackend::Sqlite
    }
}

pub(super) fn load_space_record_tx(conn: &Connection, space_id: &str) -> Result<SpaceRecord> {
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

pub(super) fn insert_event_tx(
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

pub(super) fn load_space_info_tx(conn: &Connection, space_id: &str) -> Result<SpaceInfo> {
    let (id, name): (String, String) = conn.query_row(
        "SELECT id, name FROM spaces WHERE id = ?1",
        params![space_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;

    let agents = {
        let mut stmt =
            conn.prepare("SELECT id, space_id, name FROM agents WHERE space_id = ?1 ORDER BY id")?;
        let rows = stmt.query_map(params![space_id], |row| {
            let raw_id: String = row.get(0)?;
            Ok(AgentInfo {
                id: portable_agent_id(space_id, &raw_id),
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
            let raw_agent: String = row.get(2)?;
            Ok(ThreadInfo {
                id: row.get(0)?,
                space_id: row.get(1)?,
                agent_id: portable_agent_id(space_id, &raw_agent),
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

/// Finds the `agents` row of an agent in one space. Older builds stored the id
/// as `<agent>` or as `<space_id>:<agent>`; both are accepted, and the plain
/// form wins if both exist.
pub(super) fn resolve_agent_row(
    conn: &Connection,
    space_id: &str,
    agent_id: &str,
) -> Result<Option<String>> {
    let plain = portable_agent_id(space_id, agent_id);
    let scoped = format!("{space_id}:{plain}");
    Ok(conn
        .query_row(
            "SELECT id FROM agents WHERE space_id = ?1 AND id IN (?2, ?3)
             ORDER BY (id = ?2) DESC LIMIT 1",
            params![space_id, plain, scoped],
            |row| row.get(0),
        )
        .optional()?)
}

/// Returns the `agents` row id for an agent in one space, creating the row if
/// it is missing. `agents.id` is global, so the row uses the space-scoped id
/// only when another space already owns the plain one.
pub(super) fn ensure_agent_row(
    conn: &Connection,
    space_id: &str,
    agent_id: &str,
    name: &str,
    now: &str,
) -> Result<String> {
    if let Some(id) = resolve_agent_row(conn, space_id, agent_id)? {
        return Ok(id);
    }
    let plain = portable_agent_id(space_id, agent_id);
    let taken: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM agents WHERE id = ?1)",
        params![plain],
        |row| row.get(0),
    )?;
    let id = if taken {
        format!("{space_id}:{plain}")
    } else {
        plain
    };
    conn.execute(
        "INSERT INTO agents (id, space_id, name, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![id, space_id, name, now],
    )?;
    Ok(id)
}

pub(super) fn portable_agent_id(space_id: &str, raw_agent_id: &str) -> String {
    raw_agent_id
        .strip_prefix(&format!("{space_id}:"))
        .unwrap_or(raw_agent_id)
        .to_string()
}

pub(super) fn outcome_to_str(outcome: &RunOutcome) -> &'static str {
    match outcome {
        RunOutcome::Succeeded => "succeeded",
        RunOutcome::Failed => "failed",
        RunOutcome::Cancelled => "cancelled",
        RunOutcome::Interrupted => "interrupted",
        RunOutcome::SandboxLost => "sandbox_lost",
    }
}

pub(super) fn parse_outcome(s: &str) -> Option<RunOutcome> {
    match s {
        "succeeded" => Some(RunOutcome::Succeeded),
        "failed" => Some(RunOutcome::Failed),
        "cancelled" => Some(RunOutcome::Cancelled),
        "interrupted" => Some(RunOutcome::Interrupted),
        "sandbox_lost" => Some(RunOutcome::SandboxLost),
        _ => None,
    }
}

pub(super) fn slugify(input: &str) -> String {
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

pub(super) fn now_rfc3339() -> String {
    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}
