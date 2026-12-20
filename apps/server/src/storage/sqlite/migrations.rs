//! Applies the schema migrations in `migrations/sqlite`.
//!
//! `build.rs` embeds every file of that folder in filename order. The table
//! `schema_migrations` records each applied migration by name, so a migration
//! that was merged late still runs, even if newer ones already did.

use std::collections::HashSet;

use anyhow::{Context, Result};
use rusqlite::{Connection, Transaction, TransactionBehavior, params};

use super::now_rfc3339;

pub(super) struct Migration {
    /// The file name without `.sql`.
    name: &'static str,
    sql: &'static str,
}

/// Every migration of this build, in filename order.
pub(super) const MIGRATIONS: &[Migration] =
    include!(concat!(env!("OUT_DIR"), "/sqlite_migrations.rs"));

/// Migrations that older builds tracked with `PRAGMA user_version`: version N
/// means that the first N names ran. This list is closed. Never add to it.
const NUMBERED_MIGRATIONS: [&str; 11] = [
    "202612191209_conversations_runs_and_event_log",
    "202612191313_space_registry_and_project_bindings",
    "202612191339_credentials_and_usage_records",
    "202612191426_proposals",
    "202612191617_plan_runs_nodes_and_attempts",
    "202612191639_plan_multi_attempt_and_fair_claiming",
    "202612191651_plan_revisions",
    "202612191703_git_leases_checkouts_and_deferred_turns",
    "202612191706_plan_notification_resume_tracking",
    "202612191754_proposal_notices",
    "202612201355_merge_duplicate_agent_rows",
];

/// Applies every migration that the database does not have yet. `migrations`
/// must be in filename order.
pub(super) fn apply_missing(conn: &Connection, migrations: &[Migration]) -> Result<()> {
    ensure_tracking_table(conn)?;

    let applied = applied_names(conn)?;
    for name in &applied {
        if !migrations.iter().any(|m| m.name == name) {
            tracing::warn!(
                migration = %name,
                "the database has a migration that this build does not know; a newer build may have opened it"
            );
        }
    }

    let applied: HashSet<String> = applied.into_iter().collect();
    for migration in migrations.iter().filter(|m| !applied.contains(m.name)) {
        apply(conn, migration)
            .with_context(|| format!("failed to apply migration {}", migration.name))?;
    }
    Ok(())
}

/// Creates `schema_migrations`. A database from a build that used
/// `user_version` gets its applied migrations recorded in the same transaction.
fn ensure_tracking_table(conn: &Connection) -> Result<()> {
    if has_tracking_table(conn)? {
        return Ok(());
    }
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)
        .context("failed to lock the database to create schema_migrations")?;
    // Another process may have created it while this one waited for the lock.
    if has_tracking_table(&tx)? {
        return Ok(());
    }
    tx.execute_batch(
        "CREATE TABLE schema_migrations (
             name TEXT PRIMARY KEY NOT NULL,
             applied_at TEXT NOT NULL
         );",
    )
    .context("failed to create schema_migrations")?;

    let version = user_version(&tx)?;
    let already_run = usize::try_from(version).unwrap_or(0);
    if already_run > NUMBERED_MIGRATIONS.len() {
        tracing::warn!(
            user_version = version,
            "the database has a higher user_version than any build has used"
        );
    }
    for name in NUMBERED_MIGRATIONS.iter().take(already_run) {
        record(&tx, name)?;
    }
    tx.commit().context("failed to commit schema_migrations")
}

fn apply(conn: &Connection, migration: &Migration) -> Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    // Another process may have applied it while this one waited for the lock.
    let done: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM schema_migrations WHERE name = ?1)",
        params![migration.name],
        |row| row.get(0),
    )?;
    if done {
        return Ok(());
    }
    tx.execute_batch(migration.sql)?;
    record(&tx, migration.name)?;
    // Builds that only know `user_version` must not run these again.
    if let Some(index) = NUMBERED_MIGRATIONS
        .iter()
        .position(|name| *name == migration.name)
    {
        tx.pragma_update(None, "user_version", index as i64 + 1)?;
    }
    tx.commit()?;
    Ok(())
}

fn record(conn: &Connection, name: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO schema_migrations (name, applied_at) VALUES (?1, ?2)",
        params![name, now_rfc3339()],
    )
    .with_context(|| format!("failed to record migration {name}"))?;
    Ok(())
}

fn has_tracking_table(conn: &Connection) -> Result<bool> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'schema_migrations')",
        [],
        |row| row.get(0),
    )
    .context("failed to look for schema_migrations")
}

fn applied_names(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT name FROM schema_migrations ORDER BY name")?;
    let rows = stmt.query_map([], |row| row.get(0))?;
    rows.collect::<std::result::Result<_, _>>()
        .context("failed to read schema_migrations")
}

fn user_version(conn: &Connection) -> Result<i64> {
    conn.query_row("PRAGMA user_version", [], |row| row.get(0))
        .context("failed to read PRAGMA user_version")
}

#[cfg(test)]
#[path = "migrations_tests.rs"]
mod tests;
