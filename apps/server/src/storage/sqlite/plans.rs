use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use super::{Storage, now_rfc3339};
use crate::storage::plan_rules;
use crate::types::{
    API_VERSION, AttemptId, EventEnvelope, NewPlanRun, NodeId, PlanNodeSnapshot, PlanRunId,
    PlanRunSnapshot, RunId, SpaceId, ThreadId,
};

impl Storage {
    pub fn insert_plan_run(&self, run: &NewPlanRun) -> Result<PlanRunSnapshot> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();
        let id: PlanRunId = format!("plan_{}", Uuid::new_v4().simple()).into();
        tx.execute(
            "INSERT INTO plan_runs (
                id, space_id, operation_id, parent_thread_id, parent_run_id,
                dispatcher_agent_id, root_agent_id, parent_agent_id, ancestry_json, depth,
                source_path, source_revision, source_bytes, title, goal, graph_revision,
                status, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, 1, 'running', ?16, ?16)",
            params![
                id,
                run.space_id,
                run.operation_id,
                run.parent_thread_id,
                run.parent_run_id,
                run.dispatcher_agent_id,
                run.root_agent_id,
                run.parent_agent_id,
                serde_json::to_string(&run.ancestry)?,
                run.depth as i64,
                run.source_path,
                run.source_revision,
                run.source_bytes,
                run.title,
                run.goal,
                now
            ],
        )?;
        let mut nodes = run.nodes.clone();
        plan_rules::refresh_ready(&mut nodes);
        save_nodes(&tx, &id, &[], &nodes)?;
        let plan = load_plan_run(&tx, &run.space_id, &id)?
            .ok_or_else(|| anyhow::anyhow!("inserted plan run missing"))?;
        self.commit_plan(tx, &run.space_id)?;
        Ok(plan)
    }

    pub fn get_plan_run(
        &self,
        space_id: &SpaceId,
        plan_run_id: &PlanRunId,
    ) -> Result<Option<PlanRunSnapshot>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        load_plan_run(&conn, space_id, plan_run_id)
    }

    pub fn find_plan_run_by_operation(
        &self,
        space_id: &SpaceId,
        operation_id: &str,
    ) -> Result<Option<PlanRunSnapshot>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let id: Option<PlanRunId> = conn
            .query_row(
                "SELECT id FROM plan_runs WHERE space_id = ?1 AND operation_id = ?2",
                params![space_id, operation_id],
                |row| row.get(0),
            )
            .optional()?;
        match id {
            Some(id) => load_plan_run(&conn, space_id, &id),
            None => Ok(None),
        }
    }

    pub fn list_plan_runs(&self, space_id: &SpaceId) -> Result<Vec<PlanRunSnapshot>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt =
            conn.prepare("SELECT id FROM plan_runs WHERE space_id = ?1 ORDER BY created_at ASC")?;
        let ids: Vec<PlanRunId> = stmt
            .query_map(params![space_id], |row| row.get(0))?
            .collect::<std::result::Result<_, _>>()?;
        let mut out = Vec::new();
        for id in ids {
            if let Some(run) = load_plan_run(&conn, space_id, &id)? {
                out.push(run);
            }
        }
        Ok(out)
    }

    pub fn bind_attempt_launch(
        &self,
        attempt_id: &AttemptId,
        child_thread_id: &ThreadId,
        child_run_id: &RunId,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let row: Option<(SpaceId, PlanRunId, NodeId)> = tx
            .query_row(
                "SELECT space_id, plan_run_id, node_id FROM plan_attempts WHERE id = ?1",
                params![attempt_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let Some((space_id, plan_run_id, node_id)) = row else {
            bail!("plan attempt not found");
        };
        let updated = tx.execute(
            "UPDATE plan_attempts SET child_thread_id = ?1, child_run_id = ?2, state = 'running'
             WHERE id = ?3 AND state IN ('claimed', 'running')",
            params![child_thread_id, child_run_id, attempt_id],
        )?;
        if updated == 0 {
            return Ok(());
        }
        tx.execute(
            "UPDATE plan_nodes SET child_thread_id = ?1, child_run_id = ?2
             WHERE plan_run_id = ?3 AND node_id = ?4 AND attempt_id = ?5",
            params![
                child_thread_id,
                child_run_id,
                plan_run_id,
                node_id,
                attempt_id
            ],
        )?;
        self.commit_plan(tx, &space_id)
    }

    /// Commits a change to the plans of a space and tells the open pages.
    pub(super) fn commit_plan(
        &self,
        tx: rusqlite::Transaction<'_>,
        space_id: &SpaceId,
    ) -> Result<()> {
        tx.commit()?;
        self.hub
            .publish(EventEnvelope::change(space_id, "plans.changed"));
        Ok(())
    }
}

/// Loads a plan, changes it and writes what is different. Returns the changed plan.
pub(super) fn change_plan(
    tx: &rusqlite::Transaction<'_>,
    space_id: &SpaceId,
    plan_run_id: &PlanRunId,
    now: &str,
    change: impl FnOnce(&mut PlanRunSnapshot) -> Result<()>,
) -> Result<PlanRunSnapshot> {
    let Some(before) = load_plan_run(tx, space_id, plan_run_id)? else {
        bail!("plan run not found");
    };
    let mut plan = before.clone();
    change(&mut plan)?;
    if plan != before {
        plan.updated_at = now.to_string();
        tx.execute(
            "UPDATE plan_runs SET status = ?1, graph_revision = ?2, updated_at = ?3 WHERE id = ?4",
            params![plan.status, plan.graph_revision, now, plan_run_id],
        )?;
        save_nodes(tx, plan_run_id, &before.nodes, &plan.nodes)?;
    }
    Ok(plan)
}

pub(super) fn save_nodes(
    tx: &rusqlite::Transaction<'_>,
    plan_run_id: &PlanRunId,
    before: &[PlanNodeSnapshot],
    after: &[PlanNodeSnapshot],
) -> Result<()> {
    for node in before {
        if !after.iter().any(|n| n.node_id == node.node_id) {
            tx.execute(
                "DELETE FROM plan_nodes WHERE plan_run_id = ?1 AND node_id = ?2",
                params![plan_run_id, node.node_id],
            )?;
        }
    }
    for node in after.iter().filter(|node| !before.contains(node)) {
        tx.execute(
            "INSERT OR REPLACE INTO plan_nodes (
                plan_run_id, node_id, phase, agent_id, title, detail, artifact,
                depends_on_json, state, child_thread_id, child_run_id, attempt_id,
                depth, ancestry_json
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                plan_run_id,
                node.node_id,
                node.phase,
                node.agent_id,
                node.title,
                node.detail,
                node.artifact,
                serde_json::to_string(&node.depends_on)?,
                node.state,
                node.child_thread_id,
                node.child_run_id,
                node.attempt_id,
                node.depth,
                serde_json::to_string(&node.ancestry)?
            ],
        )?;
    }
    Ok(())
}

pub(super) fn load_plan_run(
    conn: &rusqlite::Connection,
    space_id: &SpaceId,
    plan_run_id: &PlanRunId,
) -> Result<Option<PlanRunSnapshot>> {
    let plan = conn
        .query_row(
            "SELECT id, space_id, operation_id, parent_thread_id, parent_run_id,
                    dispatcher_agent_id, root_agent_id, parent_agent_id, ancestry_json, depth,
                    source_path, source_revision, title, goal, graph_revision, status,
                    created_at, updated_at
             FROM plan_runs WHERE id = ?1 AND space_id = ?2",
            params![plan_run_id, space_id],
            |row| {
                let ancestry_json: String = row.get(8)?;
                Ok(PlanRunSnapshot {
                    v: API_VERSION,
                    plan_run_id: row.get(0)?,
                    space_id: row.get(1)?,
                    operation_id: row.get(2)?,
                    parent_thread_id: row.get(3)?,
                    parent_run_id: row.get(4)?,
                    dispatcher_agent_id: row.get(5)?,
                    root_agent_id: row.get(6)?,
                    parent_agent_id: row.get(7)?,
                    ancestry: serde_json::from_str(&ancestry_json).unwrap_or_default(),
                    depth: row.get(9)?,
                    source_path: row.get(10)?,
                    source_revision: row.get(11)?,
                    title: row.get(12)?,
                    goal: row.get(13)?,
                    graph_revision: row.get(14)?,
                    status: row.get(15)?,
                    nodes: Vec::new(),
                    revisions: Vec::new(),
                    created_at: row.get(16)?,
                    updated_at: row.get(17)?,
                })
            },
        )
        .optional()?;
    let Some(mut plan) = plan else {
        return Ok(None);
    };
    plan.nodes = load_plan_nodes(conn, plan_run_id)?;
    plan.revisions = load_plan_revisions(conn, plan_run_id)?;
    Ok(Some(plan))
}

fn load_plan_revisions(
    conn: &rusqlite::Connection,
    plan_run_id: &PlanRunId,
) -> Result<Vec<crate::types::PlanRevisionSnapshot>> {
    let mut stmt = conn.prepare(
        "SELECT graph_revision, operation_id, reason, created_at
         FROM plan_revisions WHERE plan_run_id = ?1
         ORDER BY graph_revision ASC, created_at ASC",
    )?;
    let rows = stmt.query_map(params![plan_run_id], |row| {
        Ok(crate::types::PlanRevisionSnapshot {
            graph_revision: row.get::<_, i64>(0)? as u32,
            operation_id: row.get(1)?,
            reason: row.get(2)?,
            created_at: row.get(3)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub(super) fn load_plan_nodes(
    conn: &rusqlite::Connection,
    plan_run_id: &PlanRunId,
) -> Result<Vec<PlanNodeSnapshot>> {
    let mut stmt = conn.prepare(
        "SELECT node_id, phase, agent_id, title, detail, artifact, depends_on_json, state,
                child_thread_id, child_run_id, attempt_id, depth, ancestry_json
         FROM plan_nodes WHERE plan_run_id = ?1 ORDER BY node_id ASC",
    )?;
    let rows = stmt.query_map(params![plan_run_id], |row| {
        let depends_json: String = row.get(6)?;
        let ancestry_json: String = row.get(12)?;
        Ok(PlanNodeSnapshot {
            node_id: row.get(0)?,
            phase: row.get(1)?,
            agent_id: row.get(2)?,
            title: row.get(3)?,
            detail: row.get(4)?,
            artifact: row.get(5)?,
            depends_on: serde_json::from_str(&depends_json).unwrap_or_default(),
            state: row.get(7)?,
            child_thread_id: row.get(8)?,
            child_run_id: row.get(9)?,
            attempt_id: row.get(10)?,
            depth: row.get::<_, i64>(11)? as u32,
            ancestry: serde_json::from_str(&ancestry_json).unwrap_or_default(),
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}
