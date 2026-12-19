use std::path::Path;

use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use super::{SqliteStore, load_space_info_tx, load_space_record_tx, now_rfc3339, slugify};
use crate::storage::traits::SpaceStore;
use crate::types::{SpaceInfo, SpaceRecord};

impl SqliteStore {
    pub fn upsert_dev_space(
        &self,
        name: &str,
        project_dir: &str,
        readonly_dir: &str,
    ) -> Result<(SpaceInfo, String)> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();

        let existing_space: Option<String> = tx
            .query_row(
                "SELECT id FROM spaces WHERE name = ?1 LIMIT 1",
                params![name],
                |row| row.get(0),
            )
            .optional()?;

        let space_id = if let Some(id) = existing_space {
            tx.execute(
                "UPDATE spaces SET project_dir = ?1, readonly_dir = ?2 WHERE id = ?3",
                params![project_dir, readonly_dir, id],
            )?;
            id
        } else {
            let id = format!("space_{}", slugify(name));
            tx.execute(
                "INSERT INTO spaces (id, name, project_dir, readonly_dir, next_cursor, min_cursor, created_at)
                 VALUES (?1, ?2, ?3, ?4, 1, 0, ?5)",
                params![id, name, project_dir, readonly_dir, now],
            )?;
            id
        };

        let existing_agent: Option<String> = tx
            .query_row(
                "SELECT id FROM agents WHERE space_id = ?1 AND name = 'polvo' LIMIT 1",
                params![space_id],
                |row| row.get(0),
            )
            .optional()?;

        let agent_id = if let Some(id) = existing_agent {
            id
        } else {
            let id = format!("agent_{}_polvo", slugify(name));
            tx.execute(
                "INSERT INTO agents (id, space_id, name, created_at) VALUES (?1, ?2, 'polvo', ?3)",
                params![id, space_id, now],
            )?;
            id
        };

        let existing_thread: Option<String> = tx
            .query_row(
                "SELECT id FROM threads WHERE space_id = ?1 ORDER BY created_at ASC LIMIT 1",
                params![space_id],
                |row| row.get(0),
            )
            .optional()?;

        let thread_id = if let Some(id) = existing_thread {
            id
        } else {
            let id = format!("thread_{}_main", slugify(name));
            tx.execute(
                "INSERT INTO threads (id, space_id, agent_id, title, native_session_id, created_at, updated_at)
                 VALUES (?1, ?2, ?3, 'Main', NULL, ?4, ?4)",
                params![id, space_id, agent_id, now],
            )?;
            id
        };

        let space_info = load_space_info_tx(&tx, &space_id)?;
        tx.commit()?;
        Ok((space_info, thread_id))
    }

    pub fn list_spaces(&self) -> Result<Vec<SpaceInfo>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare("SELECT id FROM spaces ORDER BY created_at ASC, id ASC")?;
        let ids: Vec<String> = stmt
            .query_map([], |row| row.get(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let mut out = Vec::new();
        for id in ids {
            out.push(load_space_info_tx(&conn, &id)?);
        }
        Ok(out)
    }

    pub fn get_space(&self, space_id: &str) -> Result<Option<SpaceRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.query_row(
            "SELECT id, name, project_dir, readonly_dir, root_path, portable_id, main_agent_id,
                    default_model, is_clone, next_cursor, min_cursor, created_at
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
                    next_cursor: row.get(9)?,
                    min_cursor: row.get(10)?,
                    created_at: row.get(11)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn register_or_open_space(
        &self,
        root_path: &str,
        portable_id: &str,
        name: &str,
        main_agent_id: &str,
        default_model: &str,
    ) -> Result<(SpaceRecord, bool)> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();

        // 1. Exact root_path match -> reopen
        let by_root: Option<String> = tx
            .query_row(
                "SELECT id FROM spaces WHERE root_path = ?1 LIMIT 1",
                params![root_path],
                |row| row.get(0),
            )
            .optional()?;

        if let Some(id) = by_root {
            tx.execute(
                "UPDATE spaces SET name = ?1, portable_id = ?2, main_agent_id = ?3, default_model = ?4 WHERE id = ?5",
                params![name, portable_id, main_agent_id, default_model, id],
            )?;
            let rec = load_space_record_tx(&tx, &id)?;
            tx.commit()?;
            return Ok((rec, false));
        }

        // 2. Same portable_id at a different path -> move vs clone
        let existing_same_portable: Vec<(String, String)> = {
            let mut stmt = tx.prepare(
                "SELECT id, root_path FROM spaces WHERE portable_id = ?1 AND root_path != ''",
            )?;
            let rows =
                stmt.query_map(params![portable_id], |row| Ok((row.get(0)?, row.get(1)?)))?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };

        for (existing_id, old_root) in &existing_same_portable {
            if !Path::new(old_root).exists() {
                // Move detected: old path vanished, update root_path on existing local registration
                tx.execute(
                    "UPDATE spaces SET root_path = ?1, name = ?2, main_agent_id = ?3, default_model = ?4 WHERE id = ?5",
                    params![root_path, name, main_agent_id, default_model, existing_id],
                )?;
                let rec = load_space_record_tx(&tx, existing_id)?;
                tx.commit()?;
                return Ok((rec, false));
            }
        }

        let is_clone = !existing_same_portable.is_empty();
        let new_id = format!("space_{}", &Uuid::new_v4().simple().to_string()[..12]);
        let readonly_placeholder = format!("{root_path}/skills");
        tx.execute(
            "INSERT INTO spaces (id, name, project_dir, readonly_dir, root_path, portable_id, main_agent_id, default_model, is_clone, next_cursor, min_cursor, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 1, 0, ?10)",
            params![
                new_id,
                name,
                root_path,
                readonly_placeholder,
                root_path,
                portable_id,
                main_agent_id,
                default_model,
                if is_clone { 1 } else { 0 },
                now
            ],
        )?;

        let rec = load_space_record_tx(&tx, &new_id)?;
        tx.commit()?;
        Ok((rec, is_clone))
    }

    pub fn update_space_meta(
        &self,
        space_id: &str,
        name: &str,
        main_agent_id: &str,
        default_model: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE spaces SET name = ?1, main_agent_id = ?2, default_model = ?3 WHERE id = ?4",
            params![name, main_agent_id, default_model, space_id],
        )?;
        Ok(())
    }

    pub fn sync_space_agents(&self, space_id: &str, agents: &[(String, String)]) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();
        for (agent_id, agent_name) in agents {
            let exists: Option<String> = tx
                .query_row(
                    "SELECT id FROM agents WHERE id = ?1 AND space_id = ?2",
                    params![agent_id, space_id],
                    |row| row.get(0),
                )
                .optional()?;
            if exists.is_some() {
                tx.execute(
                    "UPDATE agents SET name = ?1 WHERE id = ?2 AND space_id = ?3",
                    params![agent_name, agent_id, space_id],
                )?;
            } else {
                // Use composite or space-local agent id if global PK collides across spaces
                let db_id = if tx
                    .query_row(
                        "SELECT id FROM agents WHERE id = ?1",
                        params![agent_id],
                        |r| r.get::<_, String>(0),
                    )
                    .optional()?
                    .is_some()
                {
                    format!("{space_id}:{agent_id}")
                } else {
                    agent_id.clone()
                };
                tx.execute(
                    "INSERT OR IGNORE INTO agents (id, space_id, name, created_at) VALUES (?1, ?2, ?3, ?4)",
                    params![db_id, space_id, agent_name, now],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn upsert_project_binding(
        &self,
        space_id: &str,
        project_id: &str,
        alias: &str,
        local_path: &str,
        kind: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let now = now_rfc3339();
        conn.execute(
            "INSERT INTO space_projects (space_id, project_id, alias, local_path, kind, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(space_id, project_id) DO UPDATE SET
               alias = excluded.alias,
               local_path = excluded.local_path,
               kind = excluded.kind",
            params![space_id, project_id, alias, local_path, kind, now],
        )?;
        Ok(())
    }

    pub fn list_project_bindings(
        &self,
        space_id: &str,
    ) -> Result<Vec<(String, String, String, String)>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT project_id, alias, local_path, kind FROM space_projects WHERE space_id = ?1 ORDER BY alias ASC",
        )?;
        let rows = stmt.query_map(params![space_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn delete_project_binding(&self, space_id: &str, project_id: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let deleted = conn.execute(
            "DELETE FROM space_projects WHERE space_id = ?1 AND project_id = ?2",
            params![space_id, project_id],
        )?;
        Ok(deleted > 0)
    }

    // -----------------------------------------------------------------------
    // Phase 4: Provider accounts, service credentials, space Git auth, usage dedupe
    // -----------------------------------------------------------------------
}

impl SpaceStore for SqliteStore {
    fn upsert_dev_space(
        &self,
        name: &str,
        project_dir: &str,
        readonly_dir: &str,
    ) -> Result<(SpaceInfo, String)> {
        SqliteStore::upsert_dev_space(self, name, project_dir, readonly_dir)
    }

    fn list_spaces(&self) -> Result<Vec<SpaceInfo>> {
        SqliteStore::list_spaces(self)
    }

    fn get_space(&self, space_id: &str) -> Result<Option<SpaceRecord>> {
        SqliteStore::get_space(self, space_id)
    }

    fn register_or_open_space(
        &self,
        root_path: &str,
        portable_id: &str,
        name: &str,
        main_agent_id: &str,
        default_model: &str,
    ) -> Result<(SpaceRecord, bool)> {
        SqliteStore::register_or_open_space(
            self,
            root_path,
            portable_id,
            name,
            main_agent_id,
            default_model,
        )
    }

    fn update_space_meta(
        &self,
        space_id: &str,
        name: &str,
        main_agent_id: &str,
        default_model: &str,
    ) -> Result<()> {
        SqliteStore::update_space_meta(self, space_id, name, main_agent_id, default_model)
    }

    fn sync_space_agents(&self, space_id: &str, agents: &[(String, String)]) -> Result<()> {
        SqliteStore::sync_space_agents(self, space_id, agents)
    }

    fn upsert_project_binding(
        &self,
        space_id: &str,
        project_id: &str,
        alias: &str,
        local_path: &str,
        kind: &str,
    ) -> Result<()> {
        SqliteStore::upsert_project_binding(self, space_id, project_id, alias, local_path, kind)
    }

    fn list_project_bindings(
        &self,
        space_id: &str,
    ) -> Result<Vec<(String, String, String, String)>> {
        SqliteStore::list_project_bindings(self, space_id)
    }

    fn delete_project_binding(&self, space_id: &str, project_id: &str) -> Result<bool> {
        SqliteStore::delete_project_binding(self, space_id, project_id)
    }

    fn get_agent_profile_id(&self, space_id: &str, agent_id: &str) -> Result<Option<String>> {
        SqliteStore::get_agent_profile_id(self, space_id, agent_id)
    }

    fn list_profile_links(
        &self,
        profile_id: &str,
    ) -> Result<Vec<crate::storage::sqlite::profiles::AgentLink>> {
        SqliteStore::list_profile_links(self, profile_id)
    }

    fn list_space_agent_links(
        &self,
        space_id: &str,
    ) -> Result<Vec<crate::storage::sqlite::profiles::AgentLink>> {
        SqliteStore::list_space_agent_links(self, space_id)
    }

    fn create_agent_profile(&self, display_name: &str) -> Result<String> {
        SqliteStore::create_agent_profile(self, display_name)
    }

    fn link_space_agent(
        &self,
        space_id: &str,
        agent_id: &str,
        profile_id: &str,
        revision: &str,
    ) -> Result<()> {
        SqliteStore::link_space_agent(self, space_id, agent_id, profile_id, revision)
    }

    fn unlink_space_agent(&self, space_id: &str, agent_id: &str) -> Result<()> {
        SqliteStore::unlink_space_agent(self, space_id, agent_id)
    }

    fn update_link_revision(&self, space_id: &str, agent_id: &str, revision: &str) -> Result<()> {
        SqliteStore::update_link_revision(self, space_id, agent_id, revision)
    }
}
