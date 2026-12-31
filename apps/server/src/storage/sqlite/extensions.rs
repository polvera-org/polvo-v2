use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};

use rand::RngCore;

use super::{Storage, now_rfc3339};
use crate::types::{ExtensionId, POLVO_EXTENSION, SpaceId, StoredExtensionConnection};

impl Storage {
    /// Connects an extension in a space, or changes what the space saved for it. `change` gets
    /// the row as it is, or none, and answers with the row to save.
    ///
    /// The read, `change` and the write are one transaction on the connection that writes, so no
    /// other change and no removal comes between them: two changes do not lose one, and a
    /// change never writes back what a removal took away.
    ///
    /// A new row gets the random token of its webhook path, also when it is only being set up. A
    /// change keeps it, so the address that the owner gave to the service stays good until the
    /// row is removed.
    pub fn change_extension_connection<E: From<anyhow::Error>>(
        &self,
        space_id: &SpaceId,
        extension_id: &ExtensionId,
        change: impl FnOnce(Option<StoredExtensionConnection>) -> Result<StoredExtensionConnection, E>,
    ) -> Result<(), E> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction().map_err(anyhow::Error::from)?;
        let before = saved(&tx, space_id, extension_id)?;
        let connection = change(before)?;
        tx.execute(
            "INSERT INTO extension_connections
                (space_id, extension_id, settings_json, encrypted_credentials, created_at, updated_at,
                 webhook_token, connected, webhook_checked_at, webhook_refused_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(space_id, extension_id) DO UPDATE SET
                settings_json = excluded.settings_json,
                encrypted_credentials = excluded.encrypted_credentials,
                connected = excluded.connected,
                webhook_checked_at = excluded.webhook_checked_at,
                webhook_refused_at = excluded.webhook_refused_at,
                updated_at = excluded.updated_at",
            params![
                space_id,
                extension_id.as_str(),
                connection.settings_json,
                connection.encrypted_credentials,
                now_rfc3339(),
                new_webhook_token(),
                connection.connected,
                connection.webhook_checked_at,
                connection.webhook_refused_at
            ],
        )
        .map_err(anyhow::Error::from)?;
        tx.commit().map_err(anyhow::Error::from)?;
        Ok(())
    }

    /// What the space saved for an extension, connected or only being set up.
    pub fn extension_connection(
        &self,
        space_id: &SpaceId,
        extension_id: &ExtensionId,
    ) -> Result<Option<StoredExtensionConnection>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        saved(&conn, space_id, extension_id)
    }

    /// The token of the extension's webhook path in the space, connected or only being set up.
    /// Polvo's own extension has none.
    pub fn webhook_token(
        &self,
        space_id: &SpaceId,
        extension_id: &ExtensionId,
    ) -> Result<Option<String>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        conn.query_row(
            "SELECT webhook_token FROM extension_connections
             WHERE space_id = ?1 AND extension_id = ?2",
            params![space_id, extension_id.as_str()],
            |row| row.get(0),
        )
        .optional()
        .map(Option::flatten)
        .map_err(Into::into)
    }

    /// The row whose webhook path has this token, with its space and its extension. It may only be
    /// being set up.
    pub fn connection_of_webhook(
        &self,
        token: &str,
    ) -> Result<Option<(SpaceId, String, StoredExtensionConnection)>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        conn.query_row(
            "SELECT space_id, extension_id, settings_json, encrypted_credentials, connected,
                webhook_checked_at, webhook_refused_at
             FROM extension_connections WHERE webhook_token = ?1",
            params![token],
            |row| {
                let connection = StoredExtensionConnection {
                    settings_json: row.get(2)?,
                    encrypted_credentials: row.get(3)?,
                    connected: row.get(4)?,
                    webhook_checked_at: row.get(5)?,
                    webhook_refused_at: row.get(6)?,
                };
                Ok((row.get::<_, String>(0)?.into(), row.get(1)?, connection))
            },
        )
        .optional()
        .map_err(Into::into)
    }

    /// Notes that a request passed the check of the webhook address now.
    pub fn note_webhook_check(&self, space_id: &SpaceId, extension_id: &ExtensionId) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE extension_connections SET webhook_checked_at = ?3, webhook_refused_at = NULL
             WHERE space_id = ?1 AND extension_id = ?2",
            params![space_id, extension_id.as_str(), now_rfc3339()],
        )?;
        self.announce_events(space_id);
        Ok(())
    }

    /// Notes that a request to the webhook address had a wrong signature. Only the first one
    /// before any passed: who knows the address cannot make Polvo write again and again.
    pub fn note_webhook_refusal(
        &self,
        space_id: &SpaceId,
        extension_id: &ExtensionId,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let noted = conn.execute(
            "UPDATE extension_connections SET webhook_refused_at = ?3
             WHERE space_id = ?1 AND extension_id = ?2
               AND webhook_checked_at IS NULL AND webhook_refused_at IS NULL",
            params![space_id, extension_id.as_str(), now_rfc3339()],
        )?;
        if noted == 1 {
            self.announce_events(space_id);
        }
        Ok(())
    }

    /// The extensions that the owner connected in the space, also one whose folder is gone. Not
    /// Polvo's own: it gives an agent nothing to use, and the owner nothing to remove.
    pub fn connected_extensions(&self, space_id: &SpaceId) -> Result<Vec<String>> {
        let saved = self.saved_extensions(space_id)?.into_iter();
        Ok(saved.filter_map(|(id, on)| on.then_some(id)).collect())
    }

    /// The same, with those that are only being set up. Each says whether it is connected.
    pub fn saved_extensions(&self, space_id: &SpaceId) -> Result<Vec<(String, bool)>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let mut rows = conn.prepare(
            "SELECT extension_id, connected FROM extension_connections
             WHERE space_id = ?1 AND extension_id <> ?2",
        )?;
        let saved = rows.query_map(params![space_id, POLVO_EXTENSION], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;
        saved.collect::<rusqlite::Result<_>>().map_err(Into::into)
    }

    /// Removes the connection, or what was set up for one, and with it the secrets. False if
    /// there was none.
    pub fn delete_extension_connection(
        &self,
        space_id: &SpaceId,
        extension_id: &ExtensionId,
    ) -> Result<bool> {
        // The lock is free again when this statement ends, before the pages are told.
        let n = self.conn.lock().expect("sqlite mutex poisoned").execute(
            "DELETE FROM extension_connections WHERE space_id = ?1 AND extension_id = ?2",
            params![space_id, extension_id.as_str()],
        )?;
        if n > 0 {
            self.announce_events(space_id);
        }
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

    /// Whether a try of a workflow step was written down as one that started its action.
    pub fn action_step_started(&self, step_key: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let found = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM started_action_steps WHERE step_key = ?1)",
            params![step_key],
            |row| row.get(0),
        )?;
        Ok(found)
    }
}

/// 256 random bits as text: too many to guess, and safe in a path.
fn new_webhook_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

fn saved(
    conn: &Connection,
    space_id: &SpaceId,
    extension_id: &ExtensionId,
) -> Result<Option<StoredExtensionConnection>> {
    conn.query_row(
        "SELECT settings_json, encrypted_credentials, connected, webhook_checked_at,
            webhook_refused_at
         FROM extension_connections
         WHERE space_id = ?1 AND extension_id = ?2",
        params![space_id, extension_id.as_str()],
        |row| {
            Ok(StoredExtensionConnection {
                settings_json: row.get(0)?,
                encrypted_credentials: row.get(1)?,
                connected: row.get(2)?,
                webhook_checked_at: row.get(3)?,
                webhook_refused_at: row.get(4)?,
            })
        },
    )
    .optional()
    .map_err(Into::into)
}
