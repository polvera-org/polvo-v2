use anyhow::Result;
use rusqlite::{OptionalExtension, params};

use super::{Storage, now_rfc3339};
use crate::types::{ExtensionId, SpaceId, StoredExtensionConnection};

impl Storage {
    /// Connects an extension in a space, or replaces what the space saved for it.
    pub fn save_extension_connection(
        &self,
        space_id: &SpaceId,
        extension_id: &ExtensionId,
        connection: &StoredExtensionConnection,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "INSERT INTO extension_connections
                (space_id, extension_id, settings_json, encrypted_credentials, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)
             ON CONFLICT(space_id, extension_id) DO UPDATE SET
                settings_json = excluded.settings_json,
                encrypted_credentials = excluded.encrypted_credentials,
                updated_at = excluded.updated_at",
            params![
                space_id,
                extension_id.as_str(),
                connection.settings_json,
                connection.encrypted_credentials,
                now_rfc3339()
            ],
        )?;
        Ok(())
    }

    /// What the space saved for an extension, if it is connected there.
    pub fn extension_connection(
        &self,
        space_id: &SpaceId,
        extension_id: &ExtensionId,
    ) -> Result<Option<StoredExtensionConnection>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        conn.query_row(
            "SELECT settings_json, encrypted_credentials FROM extension_connections
             WHERE space_id = ?1 AND extension_id = ?2",
            params![space_id, extension_id.as_str()],
            |row| {
                Ok(StoredExtensionConnection {
                    settings_json: row.get(0)?,
                    encrypted_credentials: row.get(1)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    /// The extensions that the space has connected, also one whose folder is gone.
    pub fn connected_extensions(&self, space_id: &SpaceId) -> Result<Vec<String>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let mut rows =
            conn.prepare("SELECT extension_id FROM extension_connections WHERE space_id = ?1")?;
        let ids = rows.query_map(params![space_id], |row| row.get(0))?;
        ids.collect::<rusqlite::Result<_>>().map_err(Into::into)
    }

    /// Removes the connection and with it the secrets. False if there was none.
    pub fn delete_extension_connection(
        &self,
        space_id: &SpaceId,
        extension_id: &ExtensionId,
    ) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let n = conn.execute(
            "DELETE FROM extension_connections WHERE space_id = ?1 AND extension_id = ?2",
            params![space_id, extension_id.as_str()],
        )?;
        Ok(n > 0)
    }

    /// Writes down that a try of a workflow step starts its action now. False when that try
    /// was written down before: the action was started then, and may have had its effect.
    pub fn start_action_step(&self, step_key: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let added = conn.execute(
            "INSERT OR IGNORE INTO started_action_steps (step_key, started_at) VALUES (?1, ?2)",
            params![step_key, now_rfc3339()],
        )?;
        Ok(added == 1)
    }
}
