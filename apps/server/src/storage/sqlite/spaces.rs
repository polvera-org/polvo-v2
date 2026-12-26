use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use super::{
    Storage, ensure_agent_row, load_space_info_tx, load_space_record_tx, now_rfc3339, slugify,
};
use crate::types::{
    AgentId, EventEnvelope, ProjectBinding, SpaceId, SpaceInfo, SpaceRecord, ThreadId,
};

impl Storage {
    pub fn upsert_dev_space(
        &self,
        name: &str,
        project_dir: &str,
        readonly_dir: &str,
    ) -> Result<(SpaceInfo, ThreadId)> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();

        let existing_space: Option<SpaceId> = tx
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
            let id: SpaceId = format!("space_{}", slugify(name)).into();
            tx.execute(
                "INSERT INTO spaces (id, name, project_dir, readonly_dir, next_cursor, created_at)
                 VALUES (?1, ?2, ?3, ?4, 1, ?5)",
                params![id, name, project_dir, readonly_dir, now],
            )?;
            id
        };

        let existing_agent: Option<AgentId> = tx
            .query_row(
                "SELECT id FROM agents WHERE space_id = ?1 AND name = 'polvo' LIMIT 1",
                params![space_id],
                |row| row.get(0),
            )
            .optional()?;

        let agent_id = if let Some(id) = existing_agent {
            id
        } else {
            let id: AgentId = format!("agent_{}_polvo", slugify(name)).into();
            tx.execute(
                "INSERT INTO agents (id, space_id, name, created_at) VALUES (?1, ?2, 'polvo', ?3)",
                params![id, space_id, now],
            )?;
            id
        };

        let existing_thread: Option<ThreadId> = tx
            .query_row(
                "SELECT id FROM threads WHERE space_id = ?1 ORDER BY created_at ASC LIMIT 1",
                params![space_id],
                |row| row.get(0),
            )
            .optional()?;

        let thread_id = if let Some(id) = existing_thread {
            id
        } else {
            let id: ThreadId = format!("thread_{}_main", slugify(name)).into();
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
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare("SELECT id FROM spaces ORDER BY created_at ASC, id ASC")?;
        let ids: Vec<SpaceId> = stmt
            .query_map([], |row| row.get(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let mut out = Vec::new();
        for id in ids {
            out.push(load_space_info_tx(&conn, &id)?);
        }
        Ok(out)
    }

    pub fn get_space(&self, space_id: &SpaceId) -> Result<Option<SpaceRecord>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        conn.query_row(
            "SELECT id, name, project_dir, readonly_dir, root_path, portable_id, main_agent_id,
                    default_model, is_clone, created_at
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
                    created_at: row.get(9)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    /// Register or open a Git-backed space by canonical `root_path` and `portable_id`.
    /// - Same `root_path` -> reopen existing local registration.
    /// - Different `root_path` with matching `portable_id`:
    ///   - If previous `root_path` no longer exists on disk -> MOVE (preserves local ID & bindings).
    ///   - If previous `root_path` still exists on disk -> CLONE (new local `space_id`, zero inherited bindings/chats).
    pub fn register_or_open_space(
        &self,
        root_path: &str,
        portable_id: &str,
        name: &str,
        main_agent_id: &AgentId,
        default_model: &str,
    ) -> Result<(SpaceRecord, bool)> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();

        // 1. Exact root_path match -> reopen
        let by_root: Option<SpaceId> = tx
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
        let existing_same_portable: Vec<(SpaceId, String)> = {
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
        let new_id: SpaceId =
            format!("space_{}", &Uuid::new_v4().simple().to_string()[..12]).into();
        let readonly_placeholder = format!("{root_path}/skills");
        tx.execute(
            "INSERT INTO spaces (id, name, project_dir, readonly_dir, root_path, portable_id, main_agent_id, default_model, is_clone, next_cursor, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 1, ?10)",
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
        space_id: &SpaceId,
        name: &str,
        main_agent_id: &AgentId,
        default_model: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE spaces SET name = ?1, main_agent_id = ?2, default_model = ?3 WHERE id = ?4",
            params![name, main_agent_id, default_model, space_id],
        )?;
        Ok(())
    }

    pub fn sync_space_agents(
        &self,
        space_id: &SpaceId,
        agents: &[(AgentId, String)],
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();
        for (agent_id, agent_name) in agents {
            let row_id = ensure_agent_row(&tx, space_id, agent_id, agent_name, &now)?;
            tx.execute(
                "UPDATE agents SET name = ?1 WHERE id = ?2",
                params![agent_name, row_id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn upsert_project_binding(
        &self,
        space_id: &SpaceId,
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
        self.event_streams
            .publish(EventEnvelope::change(space_id, "projects.changed"));
        Ok(())
    }

    pub fn list_project_bindings(&self, space_id: &SpaceId) -> Result<Vec<ProjectBinding>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT project_id, alias, local_path, kind FROM space_projects WHERE space_id = ?1 ORDER BY alias ASC",
        )?;
        let rows = stmt.query_map(params![space_id], |row| {
            Ok(ProjectBinding {
                project_id: row.get(0)?,
                alias: row.get(1)?,
                local_path: row.get(2)?,
                kind: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// The folders of the attached projects, of any space, that hold `folder`, are `folder` or are
    /// inside it. Agents of such a project can write in `folder`, or in a folder inside it.
    pub fn projects_overlapping(&self, folder: &Path) -> Result<Vec<PathBuf>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare("SELECT local_path FROM space_projects")?;
        let paths = stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(paths
            .into_iter()
            .map(PathBuf::from)
            .filter(|path| folder.starts_with(path) || path.starts_with(folder))
            .collect())
    }

    /// The local folder of each attached project, by alias. Empty if it cannot be read.
    pub fn project_folders(&self, space_id: &SpaceId) -> HashMap<String, PathBuf> {
        self.list_project_bindings(space_id)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|binding| Some((binding.alias.clone(), binding.folder()?)))
            .collect()
    }

    pub fn delete_project_binding(&self, space_id: &SpaceId, project_id: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let deleted = conn.execute(
            "DELETE FROM space_projects WHERE space_id = ?1 AND project_id = ?2",
            params![space_id, project_id],
        )?;
        if deleted > 0 {
            self.event_streams
                .publish(EventEnvelope::change(space_id, "projects.changed"));
        }
        Ok(deleted > 0)
    }
}
