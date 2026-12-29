mod activity;
mod arms;
mod as_text;
mod conversations;
mod credentials;
mod delegations;
mod delete_agent;
mod delete_thread;
mod event_rules;
mod extensions;
mod limits;
mod messages;
#[cfg(test)]
mod migration_name;
mod migrations;
mod profiles;
mod proposal_notices;
mod proposals;
mod queued_messages;
mod received_events;
mod rename_agent;
mod runs;
mod schedules;
mod spaces;
mod task_changes;
mod threads;
mod trace;
mod usage;
mod usage_summary;
mod workflow_runs;

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub use conversations::outside_message_id;
pub use delegations::{OwedResult, RunEnd, TEAMMATE_CALLER};
pub use delete_agent::AgentInUse;
pub use rename_agent::AgentBusy;
pub use threads::Messages;

use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};

use crate::events::EventStreams;
use crate::storage::StorageError;
use crate::types::{
    API_VERSION, AgentId, AgentInfo, EventEnvelope, QueuedMessageId, RunId, SpaceId, SpaceInfo,
    SpaceRecord, ThreadId, ThreadInfo,
};

impl From<rusqlite::Error> for StorageError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Other(value.into())
    }
}

/// Whether a teammate started a chat: its first message is a teammate's task, not the owner's.
/// A column of a query on `threads`.
const STARTED_BY_A_TEAMMATE: &str = "COALESCE((SELECT m.role = 'teammate' FROM messages m
              WHERE m.space_id = threads.space_id AND m.thread_id = threads.id
              ORDER BY m.created_at ASC, m.rowid ASC LIMIT 1), 0)";

/// Cloneable handle to the database and to the streams that follow it.
#[derive(Clone)]
pub struct Storage {
    /// The connection that writes.
    conn: Arc<Mutex<Connection>>,
    /// A second connection for the functions that only read, so that they do not wait for a
    /// write. It sees every write that has ended. A database in memory has one connection, and
    /// this is the same one.
    reads: Arc<Mutex<Connection>>,
    /// The waiting messages that a running turn is asked to take now. Only in memory: after a restart
    /// no turn runs.
    offered: Arc<Mutex<HashSet<QueuedMessageId>>>,
    pub event_streams: EventStreams,
}

impl Storage {
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent).context("failed to create db parent dir")?;
        }
        let mut conn = Connection::open(db_path).context("failed to open sqlite db")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(db_path, std::fs::Permissions::from_mode(0o600));
        }
        prepare(&mut conn)?;
        let reads = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .context("failed to open sqlite db for reading")?;
        reads.busy_timeout(BUSY_TIMEOUT)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            reads: Arc::new(Mutex::new(reads)),
            offered: Default::default(),
            event_streams: EventStreams::default(),
        })
    }

    pub fn open_in_memory() -> Result<Self> {
        let mut conn =
            Connection::open_in_memory().context("failed to open in-memory sqlite db")?;
        prepare(&mut conn)?;
        let conn = Arc::new(Mutex::new(conn));
        Ok(Self {
            reads: conn.clone(),
            conn,
            offered: Default::default(),
            event_streams: EventStreams::default(),
        })
    }
}

/// Polvo's database, in the data folder. The workflow engine keeps its runs in it too.
pub const DATABASE_FILE: &str = "polvo.sqlite3";

const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// With `synchronous = NORMAL` a commit does not wait for the disk, which on a slow disk takes from
/// 30 ms to a second each time, and a turn commits every piece of a reply. The file cannot break,
/// and nothing is lost when Polvo stops or crashes. If the machine loses power, the commits of the
/// last moments can be missing. The disk is still waited for at a checkpoint, about every 4 MB of
/// writes, by the commit that reaches it.
///
/// A transaction is the only writer from its start. The workflow engine writes to the same file
/// through a connection of its own, and SQLite fails a transaction at once that has read, and
/// then writes after another connection did. This way one waits for the other.
fn prepare(conn: &mut Connection) -> Result<()> {
    conn.busy_timeout(BUSY_TIMEOUT)?;
    conn.set_transaction_behavior(TransactionBehavior::Immediate);
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;",
    )
    .context("failed to configure sqlite pragmas")?;
    migrations::apply_missing(conn, migrations::MIGRATIONS)
}

pub(super) fn load_space_record_tx(conn: &Connection, space_id: &SpaceId) -> Result<SpaceRecord> {
    conn.query_row(
        "SELECT id, name, project_dir, readonly_dir, root_path, portable_id, main_agent_id,
                default_model, is_clone, created_at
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
                created_at: row.get(9)?,
            })
        },
    )
    .map_err(Into::into)
}

/// Gives an event the next number of its space. Saves it only if a thread snapshot reads it: the
/// other kinds tell open pages what is already in a table.
pub(super) fn insert_event_tx(
    conn: &Connection,
    space_id: &SpaceId,
    thread_id: &ThreadId,
    run_id: Option<&RunId>,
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
    if matches!(
        kind,
        "tool.started" | "tool.finished" | "agent_files.synced"
    ) {
        let data_json = serde_json::to_string(data)?;
        conn.execute(
            "INSERT INTO events (space_id, cursor, thread_id, run_id, kind, data_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![space_id, cursor, thread_id, run_id, kind, data_json, now],
        )?;
    }
    Ok(EventEnvelope {
        v: API_VERSION,
        space_id: space_id.clone(),
        cursor,
        thread_id: thread_id.clone(),
        run_id: run_id.cloned(),
        kind: kind.to_string(),
        created_at: now.to_string(),
        data: data.clone(),
    })
}

pub(super) fn load_space_info_tx(conn: &Connection, space_id: &SpaceId) -> Result<SpaceInfo> {
    let (id, name): (SpaceId, String) = conn.query_row(
        "SELECT id, name FROM spaces WHERE id = ?1",
        params![space_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;

    let agents = {
        // The main agent first, under either form of its row id.
        let mut stmt = conn.prepare(
            "SELECT a.id, a.space_id, a.name FROM agents a JOIN spaces s ON s.id = a.space_id
             WHERE a.space_id = ?1
             ORDER BY a.id IN (s.main_agent_id, s.id || ':' || s.main_agent_id) DESC,
                      replace(a.id, s.id || ':', '')",
        )?;
        let rows = stmt.query_map(params![space_id], |row| {
            Ok(AgentInfo {
                id: row.get::<_, AgentId>(0)?.without_space(space_id),
                space_id: row.get(1)?,
                name: row.get(2)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()?
    };

    let threads = {
        let mut stmt = conn.prepare(&format!(
            "SELECT id, space_id, agent_id, title, native_session_id, created_at, updated_at,
                    {STARTED_BY_A_TEAMMATE}
             FROM threads WHERE space_id = ?1 ORDER BY created_at ASC, id ASC"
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
    space_id: &SpaceId,
    agent_id: &AgentId,
) -> Result<Option<AgentId>> {
    let plain = agent_id.without_space(space_id);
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

/// The `agents` row of an agent that starts a chat. The row comes from the agent's folder, so an id
/// without one is no agent, or was one before it was renamed.
pub(super) fn known_agent_row(
    conn: &Connection,
    space_id: &SpaceId,
    agent_id: &AgentId,
) -> Result<AgentId> {
    resolve_agent_row(conn, space_id, agent_id)?.with_context(|| {
        let id = agent_id.without_space(space_id);
        format!("This space has no agent `{id}`")
    })
}

/// Returns the `agents` row id for an agent in one space, creating the row if
/// it is missing. `agents.id` is global, so the row uses the space-scoped id
/// only when another space already owns the plain one.
pub(super) fn ensure_agent_row(
    conn: &Connection,
    space_id: &SpaceId,
    agent_id: &AgentId,
    name: &str,
    now: &str,
) -> Result<AgentId> {
    if let Some(id) = resolve_agent_row(conn, space_id, agent_id)? {
        return Ok(id);
    }
    let plain = agent_id.without_space(space_id);
    let taken: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM agents WHERE id = ?1)",
        params![plain],
        |row| row.get(0),
    )?;
    let id = if taken {
        format!("{space_id}:{plain}").into()
    } else {
        plain
    };
    conn.execute(
        "INSERT INTO agents (id, space_id, name, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![id, space_id, name, now],
    )?;
    Ok(id)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_does_not_wait_for_a_write_and_sees_it_once_it_ended() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(&dir.path().join("polvo.sqlite3")).unwrap();
        let spaces = || storage.list_spaces().unwrap().len();

        let writer = storage.conn.lock().unwrap();
        writer
            .execute_batch(
                "BEGIN IMMEDIATE;
                 INSERT INTO spaces (id, name, project_dir, readonly_dir, next_cursor, created_at)
                 VALUES ('s', 'Space', '', '', 1, '');",
            )
            .unwrap();
        // The writer is held, as during a slow commit. This would wait for ever on one connection.
        assert_eq!(spaces(), 0);
        writer.execute_batch("COMMIT").unwrap();
        assert_eq!(spaces(), 1);
    }

    #[test]
    fn a_transaction_that_reads_first_can_still_write_beside_another_writer() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(DATABASE_FILE);
        let storage = Storage::open(&file).unwrap();
        let other = Connection::open(&file).unwrap();
        other.busy_timeout(Duration::ZERO).unwrap();
        let write = "INSERT INTO agent_profiles (profile_id, display_name, created_at, updated_at)
                     VALUES (?1, '', '', '')";
        let count = "SELECT COUNT(*) FROM agent_profiles";

        let conn = storage.conn.lock().unwrap();
        let tx = conn.unchecked_transaction().unwrap();
        let before: i64 = tx.query_row(count, [], |row| row.get(0)).unwrap();
        // The other writer comes between the read and the write: it has to wait.
        let refused = other.execute(write, ["other"]).unwrap_err();
        assert_eq!(
            refused.sqlite_error_code(),
            Some(rusqlite::ErrorCode::DatabaseBusy)
        );
        tx.execute(write, ["ours"]).unwrap();
        tx.commit().unwrap();

        other.execute(write, ["other"]).unwrap();
        let after: i64 = conn.query_row(count, [], |row| row.get(0)).unwrap();
        assert_eq!((before, after), (0, 2));
    }

    #[test]
    fn the_connection_for_reads_cannot_write() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(&dir.path().join("polvo.sqlite3")).unwrap();
        let reads = storage.reads.lock().unwrap();
        assert!(reads.execute("DELETE FROM spaces", []).is_err());
    }
}
