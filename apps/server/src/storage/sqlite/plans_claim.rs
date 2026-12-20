use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use super::{Storage, now_rfc3339};
use crate::types::{ClaimedPlanNode, NodeId, NodeState, PlanRunId, PlanState, SpaceId};

impl Storage {
    pub fn claim_ready_nodes(
        &self,
        space_id: &SpaceId,
        cap: usize,
    ) -> Result<Vec<ClaimedPlanNode>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        refresh_space_ready_nodes(&tx, space_id)?;
        let running: i64 = tx.query_row(
            "SELECT COUNT(*) FROM plan_attempts
             WHERE space_id = ?1 AND state IN ('claimed', 'running')",
            params![space_id],
            |row| row.get(0),
        )?;
        let mut slots = cap.saturating_sub(running as usize);
        let now = now_rfc3339();
        let mut claimed = Vec::new();
        while slots > 0 {
            let Some(plan_run_id) = pick_fair_plan_run(&tx, space_id)? else {
                break;
            };
            let Some(node) = load_one_ready_node(&tx, &plan_run_id)? else {
                break;
            };
            match claim_one_node(&tx, space_id, node, &now)? {
                Some(claimed_node) => {
                    claimed.push(claimed_node);
                    slots -= 1;
                }
                None => break,
            }
        }
        tx.commit()?;
        Ok(claimed)
    }
}

fn refresh_space_ready_nodes(tx: &rusqlite::Transaction<'_>, space_id: &SpaceId) -> Result<()> {
    let ids: Vec<PlanRunId> = {
        let mut stmt =
            tx.prepare("SELECT id FROM plan_runs WHERE space_id = ?1 AND status != 'cancelled'")?;
        stmt.query_map(params![space_id], |row| row.get(0))?
            .collect::<std::result::Result<_, _>>()?
    };
    for plan_run_id in ids {
        refresh_ready_nodes(tx, &plan_run_id)?;
    }
    Ok(())
}

fn pick_fair_plan_run(
    tx: &rusqlite::Transaction<'_>,
    space_id: &SpaceId,
) -> Result<Option<PlanRunId>> {
    tx.query_row(
        "SELECT r.id
         FROM plan_runs r
         WHERE r.space_id = ?1
           AND r.status != 'cancelled'
           AND EXISTS (
             SELECT 1 FROM plan_nodes n
             WHERE n.plan_run_id = r.id AND n.state = 'ready' AND n.attempt_id IS NULL
           )
         ORDER BY (
             SELECT COUNT(*) FROM plan_attempts a
             WHERE a.plan_run_id = r.id AND a.state IN ('claimed', 'running')
           ) ASC,
           COALESCE(r.last_claimed_at, r.created_at) ASC,
           r.created_at ASC
         LIMIT 1",
        params![space_id],
        |row| row.get(0),
    )
    .optional()
    .map_err(Into::into)
}

fn load_one_ready_node(
    tx: &rusqlite::Transaction<'_>,
    plan_run_id: &PlanRunId,
) -> Result<Option<ClaimedPlanNode>> {
    tx.query_row(
        "SELECT node_id, agent_id, title, detail, artifact, depends_on_json, depth
         FROM plan_nodes
         WHERE plan_run_id = ?1 AND state = 'ready' AND attempt_id IS NULL
         ORDER BY node_id ASC
         LIMIT 1",
        params![plan_run_id],
        |row| {
            let depends_json: String = row.get(5)?;
            Ok(ClaimedPlanNode {
                plan_run_id: plan_run_id.clone(),
                node_id: row.get(0)?,
                attempt_id: format!("att_{}", Uuid::new_v4().simple()).into(),
                agent_id: row.get(1)?,
                title: row.get(2)?,
                detail: row.get(3)?,
                artifact: row.get(4)?,
                depends_on: serde_json::from_str(&depends_json).unwrap_or_default(),
                depth: row.get::<_, i64>(6)? as u32,
            })
        },
    )
    .optional()
    .map_err(Into::into)
}

fn claim_one_node(
    tx: &rusqlite::Transaction<'_>,
    space_id: &SpaceId,
    node: ClaimedPlanNode,
    now: &str,
) -> Result<Option<ClaimedPlanNode>> {
    let attempt_number: i64 = tx.query_row(
        "SELECT COALESCE(MAX(attempt_number), 0) + 1 FROM plan_attempts
         WHERE plan_run_id = ?1 AND node_id = ?2",
        params![node.plan_run_id, node.node_id],
        |row| row.get(0),
    )?;
    let updated = tx.execute(
        "UPDATE plan_nodes SET state = 'running', attempt_id = ?1
         WHERE plan_run_id = ?2 AND node_id = ?3 AND state = 'ready' AND attempt_id IS NULL",
        params![node.attempt_id, node.plan_run_id, node.node_id],
    )?;
    if updated == 0 {
        return Ok(None);
    }
    tx.execute(
        "INSERT INTO plan_attempts (
            id, space_id, plan_run_id, node_id, attempt_number, child_thread_id, child_run_id,
            state, result_summary, claimed_at, finished_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, NULL, NULL, 'claimed', NULL, ?6, NULL)",
        params![
            node.attempt_id,
            space_id,
            node.plan_run_id,
            node.node_id,
            attempt_number,
            now
        ],
    )?;
    tx.execute(
        "UPDATE plan_runs SET updated_at = ?1, last_claimed_at = ?1, status = 'running'
         WHERE id = ?2 AND status != 'cancelled'",
        params![now, node.plan_run_id],
    )?;
    Ok(Some(node))
}

pub(super) fn refresh_ready_nodes(
    tx: &rusqlite::Transaction<'_>,
    plan_run_id: &PlanRunId,
) -> Result<()> {
    let status: Option<PlanState> = tx
        .query_row(
            "SELECT status FROM plan_runs WHERE id = ?1",
            params![plan_run_id],
            |row| row.get(0),
        )
        .optional()?;
    if status == Some(PlanState::Cancelled) {
        return Ok(());
    }
    let nodes = load_node_rows(tx, plan_run_id)?;
    let succeeded: std::collections::HashSet<&NodeId> = nodes
        .iter()
        .filter(|n| n.state == NodeState::Succeeded)
        .map(|n| &n.node_id)
        .collect();
    for node in &nodes {
        if !matches!(node.state, NodeState::Blocked | NodeState::Ready) {
            continue;
        }
        let ready = node.depends_on.iter().all(|dep| succeeded.contains(dep));
        let next = if ready {
            NodeState::Ready
        } else {
            NodeState::Blocked
        };
        if next != node.state {
            tx.execute(
                "UPDATE plan_nodes SET state = ?1 WHERE plan_run_id = ?2 AND node_id = ?3",
                params![next, plan_run_id, node.node_id],
            )?;
        }
    }
    Ok(())
}

struct NodeRow {
    node_id: NodeId,
    state: NodeState,
    depends_on: Vec<NodeId>,
}

fn load_node_rows(conn: &rusqlite::Connection, plan_run_id: &PlanRunId) -> Result<Vec<NodeRow>> {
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
