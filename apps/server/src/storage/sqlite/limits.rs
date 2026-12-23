use anyhow::Result;
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};

use super::Storage;
use crate::types::{AccountLimits, LimitWindow};

impl Storage {
    /// The id of the account that a turn used. A coding agent that names no account goes by the
    /// name of its provider, and then it is the first account of that provider.
    pub fn provider_account_id(&self, provider: &str, alias: &str) -> Result<Option<String>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        account_id(&conn, provider, alias)
    }

    /// Keeps a reading with its account. It replaces the limits that it names; the others stay
    /// until they reset, or go now if they do not say when that is.
    pub fn save_limits(&self, provider: &str, alias: &str, read: &[LimitWindow]) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let Some(id) = account_id(&conn, provider, alias)? else {
            return Ok(());
        };
        let stored: Option<String> = conn.query_row(
            "SELECT metadata_json -> '$.limits' FROM provider_accounts WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )?;
        let mut windows: Vec<LimitWindow> = stored
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default();
        windows.retain(|old| {
            old.resets_at.is_some_and(|at| at > Utc::now())
                && !read
                    .iter()
                    .any(|new| (&new.models, new.period) == (&old.models, old.period))
        });
        windows.extend_from_slice(read);
        windows.sort_by_key(|window| (window.models.is_some(), window.period));
        conn.execute(
            "UPDATE provider_accounts SET metadata_json = json_set(metadata_json, '$.limits', json(?2))
             WHERE id = ?1",
            params![id, serde_json::to_string(&windows)?],
        )?;
        Ok(())
    }
}

fn account_id(conn: &Connection, provider: &str, alias: &str) -> Result<Option<String>> {
    let id = conn.query_row(
        "SELECT id FROM provider_accounts WHERE provider = ?1 AND (alias = ?2 OR ?1 = ?2)
         ORDER BY alias = ?2 DESC, alias LIMIT 1",
        params![provider, alias],
        |row| row.get(0),
    );
    Ok(id.optional()?)
}

pub fn load_limits(conn: &Connection) -> Result<Vec<AccountLimits>> {
    let mut stmt = conn.prepare(
        "SELECT provider, alias, metadata_json -> '$.limits' FROM provider_accounts
         WHERE metadata_json -> '$.limits' IS NOT NULL ORDER BY provider, alias",
    )?;
    let rows = stmt.query_map([], |row| {
        let windows: String = row.get(2)?;
        Ok(AccountLimits {
            provider: row.get(0)?,
            alias: row.get(1)?,
            windows: serde_json::from_str(&windows).unwrap_or_default(),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
