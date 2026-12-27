//! The arms of this hub.

use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use super::{Storage, now_rfc3339};
use crate::auth::constant_time_eq;
use crate::types::{Arm, ArmId, ArmName, ArmState};

impl Storage {
    /// The arms, the oldest first. A row does not know if its arm is connected.
    pub fn arms(&self) -> Result<Vec<Arm>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let mut stmt =
            conn.prepare("SELECT id, name, joined_at, last_seen_at FROM arms ORDER BY rowid")?;
        let arms = stmt.query_map([], |row| {
            Ok(Arm {
                id: row.get(0)?,
                name: row.get(1)?,
                state: ArmState::Offline,
                joined_at: row.get(2)?,
                last_seen_at: row.get(3)?,
                update: None,
                workbenches: None,
            })
        })?;
        Ok(arms.collect::<rusqlite::Result<_>>()?)
    }

    /// Adds an arm. `old` is the arm that this computer is already: it gets the new name and token.
    pub fn add_arm(&self, name: &ArmName, token_hash: &str, old: Option<&ArmId>) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let replaced = conn.execute(
            "UPDATE arms SET name = ?2, token_hash = ?3, joined_at = ?4 WHERE id = ?1",
            params![old, name.as_str(), token_hash, now_rfc3339()],
        )?;
        if replaced == 1 {
            return Ok(());
        }
        let id = ArmId::from(Uuid::new_v4().to_string());
        conn.execute(
            "INSERT INTO arms (id, name, token_hash, joined_at) VALUES (?1, ?2, ?3, ?4)",
            params![id, name.as_str(), token_hash, now_rfc3339()],
        )?;
        Ok(())
    }

    pub fn arm_with_token(&self, token_hash: &str) -> Result<Option<ArmId>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare("SELECT id, token_hash FROM arms")?;
        let arms = stmt.query_map([], |row| Ok((row.get(0)?, row.get::<_, String>(1)?)))?;
        // Compares with every arm, so the time it takes says nothing about a match.
        let mut found = None;
        for arm in arms {
            let (id, known) = arm?;
            if constant_time_eq(token_hash.as_bytes(), known.as_bytes()) {
                found = Some(id);
            }
        }
        Ok(found)
    }

    /// Nothing when there is no such arm.
    pub fn arm_token_hash(&self, id: &ArmId) -> Result<Option<String>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let query = "SELECT token_hash FROM arms WHERE id = ?1";
        Ok(conn.query_row(query, [id], |row| row.get(0)).optional()?)
    }

    pub fn save_arm_seen(&self, id: &ArmId) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE arms SET last_seen_at = ?2 WHERE id = ?1",
            params![id, now_rfc3339()],
        )?;
        Ok(())
    }

    /// False when there is no such arm.
    pub fn delete_arm(&self, id: &ArmId) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        Ok(conn.execute("DELETE FROM arms WHERE id = ?1", [id])? == 1)
    }
}
