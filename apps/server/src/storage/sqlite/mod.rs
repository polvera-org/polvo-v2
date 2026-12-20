mod credentials;
mod messages;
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

const MIGRATION_0001: &str =
    include_str!("../../../migrations/sqlite/202612191209_conversations_runs_and_event_log.sql");
const MIGRATION_0002: &str =
    include_str!("../../../migrations/sqlite/202612191313_space_registry_and_project_bindings.sql");
const MIGRATION_0003: &str =
    include_str!("../../../migrations/sqlite/202612191339_credentials_and_usage_records.sql");
const MIGRATION_0004: &str = include_str!("../../../migrations/sqlite/202612191426_proposals.sql");
const MIGRATION_0005: &str =
    include_str!("../../../migrations/sqlite/202612191617_plan_runs_nodes_and_attempts.sql");
const MIGRATION_0006: &str = include_str!(
    "../../../migrations/sqlite/202612191639_plan_multi_attempt_and_fair_claiming.sql"
);
const MIGRATION_0007: &str =
    include_str!("../../../migrations/sqlite/202612191651_plan_revisions.sql");
const MIGRATION_0008: &str = include_str!(
    "../../../migrations/sqlite/202612191703_git_leases_checkouts_and_deferred_turns.sql"
);
const MIGRATION_0009: &str =
    include_str!("../../../migrations/sqlite/202612191706_plan_notification_resume_tracking.sql");
const MIGRATION_0010: &str =
    include_str!("../../../migrations/sqlite/202612191754_proposal_notices.sql");
const MIGRATION_0011: &str =
    include_str!("../../../migrations/sqlite/202612201355_merge_duplicate_agent_rows.sql");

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

        let user_version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .context("failed to read PRAGMA user_version")?;

        if user_version < 1 {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(MIGRATION_0001).context(
                "failed to apply migration 202612191209_conversations_runs_and_event_log.sql",
            )?;
            tx.pragma_update(None, "user_version", 1)
                .context("failed to update PRAGMA user_version")?;
            tx.commit()?;
        }

        if user_version < 2 {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(MIGRATION_0002).context(
                "failed to apply migration 202612191313_space_registry_and_project_bindings.sql",
            )?;
            tx.pragma_update(None, "user_version", 2)
                .context("failed to update PRAGMA user_version to 2")?;
            tx.commit()?;
        }

        if user_version < 3 {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(MIGRATION_0003).context(
                "failed to apply migration 202612191339_credentials_and_usage_records.sql",
            )?;
            tx.pragma_update(None, "user_version", 3)
                .context("failed to update PRAGMA user_version to 3")?;
            tx.commit()?;
        }

        if user_version < 4 {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(MIGRATION_0004)
                .context("failed to apply migration 202612191426_proposals.sql")?;
            tx.pragma_update(None, "user_version", 4)
                .context("failed to update PRAGMA user_version to 4")?;
            tx.commit()?;
        }

        if user_version < 5 {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(MIGRATION_0005).context(
                "failed to apply migration 202612191617_plan_runs_nodes_and_attempts.sql",
            )?;
            tx.pragma_update(None, "user_version", 5)
                .context("failed to update PRAGMA user_version to 5")?;
            tx.commit()?;
        }

        if user_version < 6 {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(MIGRATION_0006).context(
                "failed to apply migration 202612191639_plan_multi_attempt_and_fair_claiming.sql",
            )?;
            tx.pragma_update(None, "user_version", 6)
                .context("failed to update PRAGMA user_version to 6")?;
            tx.commit()?;
        }

        if user_version < 7 {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(MIGRATION_0007)
                .context("failed to apply migration 202612191651_plan_revisions.sql")?;
            tx.pragma_update(None, "user_version", 7)
                .context("failed to update PRAGMA user_version to 7")?;
            tx.commit()?;
        }

        if user_version < 8 {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(MIGRATION_0008)
                .context("failed to apply migration 202612191703_git_leases_checkouts_and_deferred_turns.sql")?;
            tx.pragma_update(None, "user_version", 8)
                .context("failed to update PRAGMA user_version to 8")?;
            tx.commit()?;
        }

        if user_version < 9 {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(MIGRATION_0009).context(
                "failed to apply migration 202612191706_plan_notification_resume_tracking.sql",
            )?;
            tx.pragma_update(None, "user_version", 9)
                .context("failed to update PRAGMA user_version to 9")?;
            tx.commit()?;
        }

        if user_version < 10 {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(MIGRATION_0010)
                .context("failed to apply migration 202612191754_proposal_notices.sql")?;
            tx.pragma_update(None, "user_version", 10)
                .context("failed to update PRAGMA user_version to 10")?;
            tx.commit()?;
        }

        if user_version < 11 {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(MIGRATION_0011)
                .context("failed to apply migration 202612201355_merge_duplicate_agent_rows.sql")?;
            tx.pragma_update(None, "user_version", 11)
                .context("failed to update PRAGMA user_version to 11")?;
            tx.commit()?;
        }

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
