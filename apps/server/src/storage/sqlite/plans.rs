use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use super::{SqliteStore, now_rfc3339};
use crate::types::{API_VERSION, ClaimedPlanNode, NewPlanRun, PlanNodeSnapshot, PlanRunSnapshot};

impl SqliteStore {
    pub fn insert_plan_run(&self, run: &NewPlanRun) -> Result<PlanRunSnapshot> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();
        let id = format!("plan_{}", Uuid::new_v4().simple());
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
        for node in &run.nodes {
            tx.execute(
                "INSERT INTO plan_nodes (
                    plan_run_id, node_id, phase, agent_id, title, detail, artifact,
                    depends_on_json, state, child_thread_id, child_run_id, attempt_id,
                    depth, ancestry_json
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL, NULL, NULL, ?10, ?11)",
                params![
                    id,
                    node.node_id,
                    node.phase,
                    node.agent_id,
                    node.title,
                    node.detail,
                    node.artifact,
                    serde_json::to_string(&node.depends_on)?,
                    node.state,
                    node.depth as i64,
                    serde_json::to_string(&node.ancestry)?
                ],
            )?;
        }
        tx.commit()?;
        drop(conn);
        self.get_plan_run(&run.space_id, &id)?
            .ok_or_else(|| anyhow::anyhow!("inserted plan run missing"))
    }

    pub fn get_plan_run(
        &self,
        space_id: &str,
        plan_run_id: &str,
    ) -> Result<Option<PlanRunSnapshot>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        load_plan_run(&conn, space_id, plan_run_id)
    }

    pub fn find_plan_run_by_operation(
        &self,
        space_id: &str,
        operation_id: &str,
    ) -> Result<Option<PlanRunSnapshot>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let id: Option<String> = conn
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

    pub fn list_plan_runs(&self, space_id: &str) -> Result<Vec<PlanRunSnapshot>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt =
            conn.prepare("SELECT id FROM plan_runs WHERE space_id = ?1 ORDER BY created_at ASC")?;
        let ids: Vec<String> = stmt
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

    pub fn claim_ready_nodes(
        &self,
        space_id: &str,
        plan_run_id: &str,
        cap: usize,
    ) -> Result<Vec<ClaimedPlanNode>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        refresh_ready_nodes(&tx, plan_run_id)?;
        let running: i64 = tx.query_row(
            "SELECT COUNT(*) FROM plan_attempts WHERE space_id = ?1 AND state IN ('claimed', 'running')",
            params![space_id],
            |row| row.get(0),
        )?;
        let slots = cap.saturating_sub(running as usize);
        if slots == 0 {
            tx.commit()?;
            return Ok(Vec::new());
        }
        let ready = load_ready_nodes(&tx, plan_run_id)?;
        let now = now_rfc3339();
        let mut claimed = Vec::new();
        for node in ready.into_iter().take(slots) {
            let attempt_id = format!("att_{}", Uuid::new_v4().simple());
            let inserted = tx.execute(
                "INSERT OR IGNORE INTO plan_attempts (
                    id, space_id, plan_run_id, node_id, child_thread_id, child_run_id,
                    state, result_summary, claimed_at, finished_at
                 ) VALUES (?1, ?2, ?3, ?4, NULL, NULL, 'claimed', NULL, ?5, NULL)",
                params![attempt_id, space_id, plan_run_id, node.node_id, now],
            )?;
            if inserted == 0 {
                continue;
            }
            tx.execute(
                "UPDATE plan_nodes SET state = 'running', attempt_id = ?1
                 WHERE plan_run_id = ?2 AND node_id = ?3 AND attempt_id IS NULL",
                params![attempt_id, plan_run_id, node.node_id],
            )?;
            claimed.push(ClaimedPlanNode {
                plan_run_id: plan_run_id.to_string(),
                attempt_id,
                ..node
            });
        }
        tx.execute(
            "UPDATE plan_runs SET updated_at = ?1 WHERE id = ?2",
            params![now, plan_run_id],
        )?;
        tx.commit()?;
        Ok(claimed)
    }

    pub fn bind_attempt_launch(
        &self,
        attempt_id: &str,
        child_thread_id: &str,
        child_run_id: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let row: Option<(String, String)> = tx
            .query_row(
                "SELECT plan_run_id, node_id FROM plan_attempts WHERE id = ?1",
                params![attempt_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((plan_run_id, node_id)) = row else {
            bail!("plan attempt not found");
        };
        tx.execute(
            "UPDATE plan_attempts SET child_thread_id = ?1, child_run_id = ?2, state = 'running'
             WHERE id = ?3",
            params![child_thread_id, child_run_id, attempt_id],
        )?;
        tx.execute(
            "UPDATE plan_nodes SET child_thread_id = ?1, child_run_id = ?2
             WHERE plan_run_id = ?3 AND node_id = ?4",
            params![child_thread_id, child_run_id, plan_run_id, node_id],
        )?;
        tx.commit()?;
        Ok(())
    }
}

fn refresh_ready_nodes(tx: &rusqlite::Transaction<'_>, plan_run_id: &str) -> Result<()> {
    let nodes = load_node_rows(tx, plan_run_id)?;
    let succeeded: std::collections::HashSet<&str> = nodes
        .iter()
        .filter(|n| n.state == "succeeded")
        .map(|n| n.node_id.as_str())
        .collect();
    for node in &nodes {
        if node.state != "blocked" && node.state != "ready" {
            continue;
        }
        let ready = node
            .depends_on
            .iter()
            .all(|dep| succeeded.contains(dep.as_str()));
        let next = if ready { "ready" } else { "blocked" };
        if next != node.state {
            tx.execute(
                "UPDATE plan_nodes SET state = ?1 WHERE plan_run_id = ?2 AND node_id = ?3",
                params![next, plan_run_id, node.node_id],
            )?;
        }
    }
    Ok(())
}

fn load_ready_nodes(
    tx: &rusqlite::Transaction<'_>,
    plan_run_id: &str,
) -> Result<Vec<ClaimedPlanNode>> {
    let mut stmt = tx.prepare(
        "SELECT node_id, agent_id, title, detail, artifact, depends_on_json, depth
         FROM plan_nodes
         WHERE plan_run_id = ?1 AND state = 'ready' AND attempt_id IS NULL
         ORDER BY node_id ASC",
    )?;
    let rows = stmt.query_map(params![plan_run_id], |row| {
        let depends_json: String = row.get(5)?;
        Ok(ClaimedPlanNode {
            plan_run_id: plan_run_id.to_string(),
            node_id: row.get(0)?,
            attempt_id: String::new(),
            agent_id: row.get(1)?,
            title: row.get(2)?,
            detail: row.get(3)?,
            artifact: row.get(4)?,
            depends_on: serde_json::from_str(&depends_json).unwrap_or_default(),
            depth: row.get::<_, i64>(6)? as u32,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

struct NodeRow {
    node_id: String,
    state: String,
    depends_on: Vec<String>,
}

fn load_node_rows(conn: &rusqlite::Connection, plan_run_id: &str) -> Result<Vec<NodeRow>> {
    let mut stmt = conn
        .prepare("SELECT node_id, state, depends_on_json FROM plan_nodes WHERE plan_run_id = ?1")?;
    let rows = stmt.query_map(params![plan_run_id], |row| {
        let depends_json: String = row.get(2)?;
        Ok(NodeRow {
            node_id: row.get(0)?,
            state: row.get(1)?,
            depends_on: serde_json::from_str(&depends_json).unwrap_or_default(),
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

fn load_plan_run(
    conn: &rusqlite::Connection,
    space_id: &str,
    plan_run_id: &str,
) -> Result<Option<PlanRunSnapshot>> {
    let row = conn
        .query_row(
            "SELECT id, space_id, operation_id, parent_thread_id, parent_run_id,
                    dispatcher_agent_id, root_agent_id, parent_agent_id, ancestry_json, depth,
                    source_path, source_revision, title, goal, graph_revision, status,
                    created_at, updated_at
             FROM plan_runs WHERE id = ?1 AND space_id = ?2",
            params![plan_run_id, space_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, Option<String>>(7)?,
                    row.get::<_, String>(8)?,
                    row.get::<_, i64>(9)?,
                    row.get::<_, Option<String>>(10)?,
                    row.get::<_, String>(11)?,
                    row.get::<_, Option<String>>(12)?,
                    row.get::<_, Option<String>>(13)?,
                    row.get::<_, i64>(14)?,
                    row.get::<_, String>(15)?,
                    row.get::<_, String>(16)?,
                    row.get::<_, String>(17)?,
                ))
            },
        )
        .optional()?;
    let Some((
        id,
        space_id,
        operation_id,
        parent_thread_id,
        parent_run_id,
        dispatcher_agent_id,
        root_agent_id,
        parent_agent_id,
        ancestry_json,
        depth,
        source_path,
        source_revision,
        title,
        goal,
        graph_revision,
        status,
        created_at,
        updated_at,
    )) = row
    else {
        return Ok(None);
    };
    Ok(Some(PlanRunSnapshot {
        v: API_VERSION,
        plan_run_id: id,
        space_id,
        operation_id,
        parent_thread_id,
        parent_run_id,
        dispatcher_agent_id,
        root_agent_id,
        parent_agent_id,
        ancestry: serde_json::from_str(&ancestry_json).unwrap_or_default(),
        depth: depth as u32,
        source_path,
        source_revision,
        title,
        goal,
        graph_revision: graph_revision as u32,
        status,
        nodes: load_plan_nodes(conn, plan_run_id)?,
        created_at,
        updated_at,
    }))
}

fn load_plan_nodes(
    conn: &rusqlite::Connection,
    plan_run_id: &str,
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
