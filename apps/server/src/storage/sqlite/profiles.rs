use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use super::{SqliteStore, now_rfc3339};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentLink {
    pub space_id: String,
    pub agent_id: String,
    pub profile_id: String,
    pub last_synced_revision: String,
}

impl SqliteStore {
    pub fn get_agent_profile_id(&self, space_id: &str, agent_id: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.query_row(
            "SELECT profile_id FROM space_agent_links WHERE space_id = ?1 AND agent_id = ?2",
            params![space_id, agent_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn list_profile_links(&self, profile_id: &str) -> Result<Vec<AgentLink>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT space_id, agent_id, profile_id, last_synced_revision
             FROM space_agent_links WHERE profile_id = ?1",
        )?;
        let rows = stmt.query_map(params![profile_id], |row| {
            Ok(AgentLink {
                space_id: row.get(0)?,
                agent_id: row.get(1)?,
                profile_id: row.get(2)?,
                last_synced_revision: row.get(3)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn list_space_agent_links(&self, space_id: &str) -> Result<Vec<AgentLink>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT space_id, agent_id, profile_id, last_synced_revision
             FROM space_agent_links WHERE space_id = ?1",
        )?;
        let rows = stmt.query_map(params![space_id], |row| {
            Ok(AgentLink {
                space_id: row.get(0)?,
                agent_id: row.get(1)?,
                profile_id: row.get(2)?,
                last_synced_revision: row.get(3)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn create_agent_profile(&self, display_name: &str) -> Result<String> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let profile_id = format!("prof_{}", Uuid::new_v4().simple());
        let now = now_rfc3339();
        conn.execute(
            "INSERT INTO agent_profiles (profile_id, display_name, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?3)",
            params![profile_id, display_name, now],
        )?;
        Ok(profile_id)
    }

    pub fn link_space_agent(
        &self,
        space_id: &str,
        agent_id: &str,
        profile_id: &str,
        revision: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let now = now_rfc3339();
        conn.execute(
            "INSERT INTO space_agent_links
                (space_id, agent_id, profile_id, last_synced_revision, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(space_id, agent_id) DO UPDATE SET
                profile_id = excluded.profile_id,
                last_synced_revision = excluded.last_synced_revision",
            params![space_id, agent_id, profile_id, revision, now],
        )?;
        conn.execute(
            "UPDATE agent_profiles SET updated_at = ?1 WHERE profile_id = ?2",
            params![now, profile_id],
        )?;
        Ok(())
    }

    pub fn unlink_space_agent(&self, space_id: &str, agent_id: &str) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let profile_id: Option<String> = conn
            .query_row(
                "SELECT profile_id FROM space_agent_links WHERE space_id = ?1 AND agent_id = ?2",
                params![space_id, agent_id],
                |row| row.get(0),
            )
            .optional()?;
        conn.execute(
            "DELETE FROM space_agent_links WHERE space_id = ?1 AND agent_id = ?2",
            params![space_id, agent_id],
        )?;
        if let Some(profile_id) = profile_id {
            let remaining: i64 = conn.query_row(
                "SELECT COUNT(*) FROM space_agent_links WHERE profile_id = ?1",
                params![profile_id],
                |row| row.get(0),
            )?;
            if remaining == 0 {
                conn.execute(
                    "DELETE FROM agent_profiles WHERE profile_id = ?1",
                    params![profile_id],
                )?;
            }
        }
        Ok(())
    }

    pub fn update_link_revision(
        &self,
        space_id: &str,
        agent_id: &str,
        revision: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE space_agent_links SET last_synced_revision = ?1
             WHERE space_id = ?2 AND agent_id = ?3",
            params![revision, space_id, agent_id],
        )?;
        Ok(())
    }
}
