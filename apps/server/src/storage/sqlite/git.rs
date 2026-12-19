use anyhow::Result;
use rusqlite::{OptionalExtension, params};

use super::SqliteStore;
use crate::storage::git_traits::{GitCheckoutRecord, GitDeferredRecord, GitLeaseRecord, GitStore};

impl SqliteStore {
    pub fn insert_git_leases(&self, leases: &[GitLeaseRecord]) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        for lease in leases {
            if lease.mode == "live" && live_writer_held(&tx, &lease.canonical_path)? {
                return Ok(false);
            }
            if let Err(err) = insert_lease_row(&tx, lease) {
                if is_constraint(&err) {
                    return Ok(false);
                }
                return Err(err.into());
            }
        }
        tx.commit()?;
        Ok(true)
    }

    pub fn list_held_git_leases(&self, canonical_path: &str) -> Result<Vec<GitLeaseRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(&lease_select(
            "WHERE canonical_path = ?1 AND state = 'held' ORDER BY created_at ASC",
        ))?;
        let rows = stmt.query_map(params![canonical_path], lease_from_row)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn list_all_held_git_leases(&self) -> Result<Vec<GitLeaseRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(&lease_select(
            "WHERE state = 'held' ORDER BY created_at ASC",
        ))?;
        let rows = stmt.query_map([], lease_from_row)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn list_git_leases_by_owner(&self, owner_id: &str) -> Result<Vec<GitLeaseRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt =
            conn.prepare(&lease_select("WHERE owner_id = ?1 ORDER BY created_at ASC"))?;
        let rows = stmt.query_map(params![owner_id], lease_from_row)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn list_git_leases_by_run(&self, run_id: &str) -> Result<Vec<GitLeaseRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(&lease_select("WHERE run_id = ?1 ORDER BY created_at ASC"))?;
        let rows = stmt.query_map(params![run_id], lease_from_row)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn update_git_lease_state(
        &self,
        lease_id: &str,
        state: &str,
        outstanding_json: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let now = super::now_rfc3339();
        if let Some(outstanding) = outstanding_json {
            conn.execute(
                "UPDATE git_leases SET state = ?1, outstanding_json = ?2, released_at = ?3
                 WHERE id = ?4",
                params![state, outstanding, now, lease_id],
            )?;
        } else {
            conn.execute(
                "UPDATE git_leases SET state = ?1, released_at = ?2 WHERE id = ?3",
                params![state, now, lease_id],
            )?;
        }
        Ok(())
    }

    pub fn insert_git_checkout(&self, checkout: &GitCheckoutRecord) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "INSERT INTO git_checkouts (
                id, lease_id, canonical_path, checkout_path, branch, base_commit, target_branch,
                owner_id, outstanding_json, state, result_commit, remote_status, verification,
                published, created_at, cleaned_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            params![
                checkout.id,
                checkout.lease_id,
                checkout.canonical_path,
                checkout.checkout_path,
                checkout.branch,
                checkout.base_commit,
                checkout.target_branch,
                checkout.owner_id,
                checkout.outstanding_json,
                checkout.state,
                checkout.result_commit,
                checkout.remote_status,
                checkout.verification,
                if checkout.published { 1 } else { 0 },
                checkout.created_at,
                checkout.cleaned_at
            ],
        )?;
        Ok(())
    }

    pub fn update_git_checkout(&self, checkout: &GitCheckoutRecord) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE git_checkouts SET outstanding_json = ?1, state = ?2, result_commit = ?3,
                    remote_status = ?4, verification = ?5, published = ?6, cleaned_at = ?7
             WHERE id = ?8",
            params![
                checkout.outstanding_json,
                checkout.state,
                checkout.result_commit,
                checkout.remote_status,
                checkout.verification,
                if checkout.published { 1 } else { 0 },
                checkout.cleaned_at,
                checkout.id
            ],
        )?;
        Ok(())
    }

    pub fn get_git_checkout(&self, checkout_id: &str) -> Result<Option<GitCheckoutRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.query_row(
            &checkout_select("WHERE id = ?1"),
            params![checkout_id],
            checkout_from_row,
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn list_git_checkouts(&self, canonical_path: &str) -> Result<Vec<GitCheckoutRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(&checkout_select(
            "WHERE canonical_path = ?1 ORDER BY created_at ASC",
        ))?;
        let rows = stmt.query_map(params![canonical_path], checkout_from_row)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn list_open_git_checkouts(&self) -> Result<Vec<GitCheckoutRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(&checkout_select(
            "WHERE state IN ('active', 'preserved', 'integrating') ORDER BY created_at ASC",
        ))?;
        let rows = stmt.query_map([], checkout_from_row)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn insert_git_deferred(&self, deferred: &GitDeferredRecord) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "INSERT INTO git_deferred (
                id, space_id, owner_kind, owner_id, run_id, thread_id, agent_id, text,
                native_session_id, readonly_dir, paths_json, reason, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                deferred.id,
                deferred.space_id,
                deferred.owner_kind,
                deferred.owner_id,
                deferred.run_id,
                deferred.thread_id,
                deferred.agent_id,
                deferred.text,
                deferred.native_session_id,
                deferred.readonly_dir,
                deferred.paths_json,
                deferred.reason,
                deferred.created_at
            ],
        )?;
        Ok(())
    }

    pub fn list_git_deferred(&self, space_id: Option<&str>) -> Result<Vec<GitDeferredRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        if let Some(space_id) = space_id {
            let mut stmt = conn.prepare(&deferred_select(
                "WHERE space_id = ?1 ORDER BY created_at ASC",
            ))?;
            let rows = stmt.query_map(params![space_id], deferred_from_row)?;
            Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
        } else {
            let mut stmt = conn.prepare(&deferred_select("ORDER BY created_at ASC"))?;
            let rows = stmt.query_map([], deferred_from_row)?;
            Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
        }
    }

    pub fn delete_git_deferred(&self, deferred_id: &str) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "DELETE FROM git_deferred WHERE id = ?1",
            params![deferred_id],
        )?;
        Ok(())
    }

    pub fn delete_git_deferred_by_run(&self, run_id: &str) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "DELETE FROM git_deferred WHERE run_id = ?1",
            params![run_id],
        )?;
        Ok(())
    }
}

impl GitStore for SqliteStore {
    fn insert_git_leases(&self, leases: &[GitLeaseRecord]) -> Result<bool> {
        SqliteStore::insert_git_leases(self, leases)
    }
    fn list_held_git_leases(&self, canonical_path: &str) -> Result<Vec<GitLeaseRecord>> {
        SqliteStore::list_held_git_leases(self, canonical_path)
    }
    fn list_all_held_git_leases(&self) -> Result<Vec<GitLeaseRecord>> {
        SqliteStore::list_all_held_git_leases(self)
    }
    fn list_git_leases_by_owner(&self, owner_id: &str) -> Result<Vec<GitLeaseRecord>> {
        SqliteStore::list_git_leases_by_owner(self, owner_id)
    }
    fn list_git_leases_by_run(&self, run_id: &str) -> Result<Vec<GitLeaseRecord>> {
        SqliteStore::list_git_leases_by_run(self, run_id)
    }
    fn update_git_lease_state(
        &self,
        lease_id: &str,
        state: &str,
        outstanding_json: Option<&str>,
    ) -> Result<()> {
        SqliteStore::update_git_lease_state(self, lease_id, state, outstanding_json)
    }
    fn insert_git_checkout(&self, checkout: &GitCheckoutRecord) -> Result<()> {
        SqliteStore::insert_git_checkout(self, checkout)
    }
    fn update_git_checkout(&self, checkout: &GitCheckoutRecord) -> Result<()> {
        SqliteStore::update_git_checkout(self, checkout)
    }
    fn get_git_checkout(&self, checkout_id: &str) -> Result<Option<GitCheckoutRecord>> {
        SqliteStore::get_git_checkout(self, checkout_id)
    }
    fn list_git_checkouts(&self, canonical_path: &str) -> Result<Vec<GitCheckoutRecord>> {
        SqliteStore::list_git_checkouts(self, canonical_path)
    }
    fn list_open_git_checkouts(&self) -> Result<Vec<GitCheckoutRecord>> {
        SqliteStore::list_open_git_checkouts(self)
    }
    fn insert_git_deferred(&self, deferred: &GitDeferredRecord) -> Result<()> {
        SqliteStore::insert_git_deferred(self, deferred)
    }
    fn list_git_deferred(&self, space_id: Option<&str>) -> Result<Vec<GitDeferredRecord>> {
        SqliteStore::list_git_deferred(self, space_id)
    }
    fn delete_git_deferred(&self, deferred_id: &str) -> Result<()> {
        SqliteStore::delete_git_deferred(self, deferred_id)
    }
    fn delete_git_deferred_by_run(&self, run_id: &str) -> Result<()> {
        SqliteStore::delete_git_deferred_by_run(self, run_id)
    }
}

fn live_writer_held(tx: &rusqlite::Transaction<'_>, canonical_path: &str) -> Result<bool> {
    let count: i64 = tx.query_row(
        "SELECT COUNT(*) FROM git_leases
         WHERE canonical_path = ?1 AND state = 'held' AND mode = 'live'",
        params![canonical_path],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

fn is_constraint(err: &rusqlite::Error) -> bool {
    matches!(
        err,
        rusqlite::Error::SqliteFailure(code, _)
            if code.code == rusqlite::ErrorCode::ConstraintViolation
    )
}

fn insert_lease_row(
    tx: &rusqlite::Transaction<'_>,
    lease: &GitLeaseRecord,
) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO git_leases (
            id, canonical_path, owner_kind, owner_id, space_id, run_id, mode, checkout_path,
            base_commit, target_branch, outstanding_json, state, created_at, released_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            lease.id,
            lease.canonical_path,
            lease.owner_kind,
            lease.owner_id,
            lease.space_id,
            lease.run_id,
            lease.mode,
            lease.checkout_path,
            lease.base_commit,
            lease.target_branch,
            lease.outstanding_json,
            lease.state,
            lease.created_at,
            lease.released_at
        ],
    )?;
    Ok(())
}

fn lease_select(where_sql: &str) -> String {
    format!(
        "SELECT id, canonical_path, owner_kind, owner_id, space_id, run_id, mode, checkout_path,
                base_commit, target_branch, outstanding_json, state, created_at, released_at
         FROM git_leases {where_sql}"
    )
}

fn lease_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<GitLeaseRecord> {
    Ok(GitLeaseRecord {
        id: row.get(0)?,
        canonical_path: row.get(1)?,
        owner_kind: row.get(2)?,
        owner_id: row.get(3)?,
        space_id: row.get(4)?,
        run_id: row.get(5)?,
        mode: row.get(6)?,
        checkout_path: row.get(7)?,
        base_commit: row.get(8)?,
        target_branch: row.get(9)?,
        outstanding_json: row.get(10)?,
        state: row.get(11)?,
        created_at: row.get(12)?,
        released_at: row.get(13)?,
    })
}

fn checkout_select(where_sql: &str) -> String {
    format!(
        "SELECT id, lease_id, canonical_path, checkout_path, branch, base_commit, target_branch,
                owner_id, outstanding_json, state, result_commit, remote_status, verification,
                published, created_at, cleaned_at
         FROM git_checkouts {where_sql}"
    )
}

fn checkout_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<GitCheckoutRecord> {
    Ok(GitCheckoutRecord {
        id: row.get(0)?,
        lease_id: row.get(1)?,
        canonical_path: row.get(2)?,
        checkout_path: row.get(3)?,
        branch: row.get(4)?,
        base_commit: row.get(5)?,
        target_branch: row.get(6)?,
        owner_id: row.get(7)?,
        outstanding_json: row.get(8)?,
        state: row.get(9)?,
        result_commit: row.get(10)?,
        remote_status: row.get(11)?,
        verification: row.get(12)?,
        published: row.get::<_, i64>(13)? != 0,
        created_at: row.get(14)?,
        cleaned_at: row.get(15)?,
    })
}

fn deferred_select(where_sql: &str) -> String {
    format!(
        "SELECT id, space_id, owner_kind, owner_id, run_id, thread_id, agent_id, text,
                native_session_id, readonly_dir, paths_json, reason, created_at
         FROM git_deferred {where_sql}"
    )
}

fn deferred_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<GitDeferredRecord> {
    Ok(GitDeferredRecord {
        id: row.get(0)?,
        space_id: row.get(1)?,
        owner_kind: row.get(2)?,
        owner_id: row.get(3)?,
        run_id: row.get(4)?,
        thread_id: row.get(5)?,
        agent_id: row.get(6)?,
        text: row.get(7)?,
        native_session_id: row.get(8)?,
        readonly_dir: row.get(9)?,
        paths_json: row.get(10)?,
        reason: row.get(11)?,
        created_at: row.get(12)?,
    })
}
