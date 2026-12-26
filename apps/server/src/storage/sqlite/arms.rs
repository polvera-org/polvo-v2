//! The arms of this hub.

use anyhow::Result;
use rusqlite::params;
use uuid::Uuid;

use super::{Storage, now_rfc3339};
use crate::types::{Arm, ArmId, ArmName, ArmState};

impl Storage {
    /// The arms, the oldest first.
    pub fn arms(&self) -> Result<Vec<Arm>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare("SELECT id, name, joined_at FROM arms ORDER BY rowid")?;
        let arms = stmt.query_map([], |row| {
            Ok(Arm {
                id: row.get(0)?,
                name: row.get(1)?,
                // No arm keeps a connection to its hub yet.
                state: ArmState::Offline,
                joined_at: row.get(2)?,
            })
        })?;
        Ok(arms.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_arm(&self, name: &ArmName, token_hash: &str) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let id = ArmId::from(Uuid::new_v4().to_string());
        conn.execute(
            "INSERT INTO arms (id, name, token_hash, joined_at) VALUES (?1, ?2, ?3, ?4)",
            params![id, name.as_str(), token_hash, now_rfc3339()],
        )?;
        Ok(())
    }

    /// False when there is no such arm.
    pub fn delete_arm(&self, id: &ArmId) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        Ok(conn.execute("DELETE FROM arms WHERE id = ?1", [id])? == 1)
    }
}
