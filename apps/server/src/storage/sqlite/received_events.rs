use anyhow::Result;
use rusqlite::params;

use super::{Storage, now_rfc3339};
use crate::types::{ExtensionId, SpaceId};

impl Storage {
    /// Saves a webhook request whose signature was checked, for `receive` to read later.
    /// False when the same request was saved before: `delivery_key` is its signature.
    pub fn save_received_event(
        &self,
        space_id: &SpaceId,
        extension_id: &ExtensionId,
        delivery_key: &str,
        headers_json: &str,
        body: &str,
    ) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let added = conn.execute(
            "INSERT INTO received_events
                (space_id, extension_id, delivery_key, headers_json, body, received_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(space_id, extension_id, delivery_key) DO NOTHING",
            params![
                space_id,
                extension_id.as_str(),
                delivery_key,
                headers_json,
                body,
                now_rfc3339()
            ],
        )?;
        Ok(added == 1)
    }
}
