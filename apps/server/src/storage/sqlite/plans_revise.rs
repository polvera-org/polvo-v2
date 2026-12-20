use std::collections::{HashMap, HashSet};

use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, params};
use serde_json::json;
use uuid::Uuid;

use super::plans_claim::refresh_ready_nodes;
use super::plans_finish::refresh_plan_status;
use super::{Storage, insert_event_tx, now_rfc3339};
use crate::storage::StoredReviseResult;
use crate::types::{
    AttemptId, NewPlanNode, NodeId, NodeState, PlanNodeSnapshot, PlanRunId, PlanState,
    RevisePlanCommit, RevisePlanResult, RunId, SpaceId, ThreadId,
};

impl Storage {
    pub fn find_plan_revision_by_operation(
        &self,
        space_id: &SpaceId,
        plan_run_id: &PlanRunId,
        operation_id: &str,
    ) -> Result<Option<crate::types::PlanRunSnapshot>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let found: Option<PlanRunId> = conn
            .query_row(
                "SELECT plan_run_id FROM plan_revisions
                 WHERE space_id = ?1 AND plan_run_id = ?2 AND operation_id = ?3",
                params![space_id, plan_run_id, operation_id],
                |row| row.get(0),
            )
            .optional()?;
        drop(conn);
        match found {
            Some(id) => self.get_plan_run(space_id, &id),
            None => Ok(None),
        }
    }

    pub fn revise_plan_run(&self, commit: &RevisePlanCommit) -> Result<StoredReviseResult> {
        if let Some(existing) = self.find_plan_revision_by_operation(
            &commit.space_id,
            &commit.plan_run_id,
            &commit.operation_id,
        )? {
            return Ok(replayed_revision(existing));
        }

        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let applied = match apply_revision_tx(&tx, commit) {
            Ok(applied) => applied,
            Err(err) => {
                drop(tx);
                drop(conn);
                if is_unique_revision(&err)
                    && let Some(existing) = self.find_plan_revision_by_operation(
                        &commit.space_id,
                        &commit.plan_run_id,
                        &commit.operation_id,
                    )?
                {
                    return Ok(replayed_revision(existing));
                }
                return Err(err);
            }
        };
        tx.commit()?;
        drop(conn);
        let snapshot = self
            .get_plan_run(&commit.space_id, &commit.plan_run_id)?
            .ok_or_else(|| anyhow::anyhow!("revised plan run missing"))?;
        Ok(StoredReviseResult {
            result: RevisePlanResult {
                snapshot,
                child_run_ids: applied.child_run_ids,
                replayed: false,
            },
            event: applied.event,
        })
    }
}

struct AppliedRevision {
    child_run_ids: Vec<RunId>,
    event: Option<crate::types::EventEnvelope>,
}

fn replayed_revision(snapshot: crate::types::PlanRunSnapshot) -> StoredReviseResult {
    StoredReviseResult {
        result: RevisePlanResult {
            snapshot,
            child_run_ids: Vec::new(),
            replayed: true,
        },
        event: None,
    }
}

fn is_unique_revision(err: &anyhow::Error) -> bool {
    err.to_string().contains("UNIQUE constraint failed")
}

fn apply_revision_tx(
    tx: &rusqlite::Transaction<'_>,
    commit: &RevisePlanCommit,
) -> Result<AppliedRevision> {
    let row: Option<(PlanState, i64, Option<ThreadId>, Option<RunId>)> = tx
        .query_row(
            "SELECT status, graph_revision, parent_thread_id, parent_run_id
             FROM plan_runs WHERE id = ?1 AND space_id = ?2",
            params![commit.plan_run_id, commit.space_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;
    let Some((status, graph_revision, parent_thread_id, parent_run_id)) = row else {
        bail!("plan run not found");
    };
    if status == PlanState::Cancelled {
        bail!("cancelled plan runs cannot be revised");
    }
    if graph_revision as u32 != commit.expected_graph_revision {
        bail!("stale graph revision");
    }

    let current = load_nodes_tx(tx, &commit.plan_run_id)?;
    let desired: HashMap<&NodeId, &NewPlanNode> =
        commit.nodes.iter().map(|n| (&n.node_id, n)).collect();
    let cancelled: HashSet<&NodeId> = commit.cancelled_nodes.iter().collect();
    validate_live_constraints(&current, &desired, &cancelled)?;

    let now = now_rfc3339();
    let mut child_run_ids = Vec::new();
    for node_id in &commit.cancelled_nodes {
        child_run_ids.extend(cancel_running_node(tx, &commit.plan_run_id, node_id, &now)?);
    }

    persist_desired_graph(tx, &commit.plan_run_id, &current, &desired, &cancelled)?;
    invalidate_stale_successes(tx, &commit.plan_run_id)?;
    refresh_ready_nodes(tx, &commit.plan_run_id)?;

    let next_revision = graph_revision + 1;
    tx.execute(
        "UPDATE plan_runs SET graph_revision = ?1, updated_at = ?2 WHERE id = ?3",
        params![next_revision, now, commit.plan_run_id],
    )?;
    refresh_plan_status(tx, &commit.plan_run_id, &now)?;

    let revision_id = format!("prev_{}", Uuid::new_v4().simple());
    tx.execute(
        "INSERT INTO plan_revisions (
            id, space_id, plan_run_id, operation_id, graph_revision, reason, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            revision_id,
            commit.space_id,
            commit.plan_run_id,
            commit.operation_id,
            next_revision,
            commit.reason,
            now
        ],
    )?;

    let payload = json!({
        "plan_run_id": commit.plan_run_id,
        "graph_revision": next_revision,
        "operation_id": commit.operation_id,
        "reason": commit.reason,
        "message": "Plan updated"
    });
    let event = if let Some(thread_id) = parent_thread_id.as_ref() {
        Some(insert_event_tx(
            tx,
            &commit.space_id,
            thread_id,
            parent_run_id.as_ref(),
            "plan.updated",
            &payload,
            &now,
        )?)
    } else {
        None
    };
    Ok(AppliedRevision {
        child_run_ids,
        event,
    })
}

fn validate_live_constraints(
    current: &[PlanNodeSnapshot],
    desired: &HashMap<&NodeId, &NewPlanNode>,
    cancelled: &HashSet<&NodeId>,
) -> Result<()> {
    let current_ids: HashSet<&NodeId> = current.iter().map(|n| &n.node_id).collect();
    for node_id in cancelled {
        if !current_ids.contains(node_id) {
            bail!("cancelled node `{node_id}` is not in the current plan");
        }
    }
    for node in current {
        match node.state {
            NodeState::Succeeded => {
                let Some(next) = desired.get(&node.node_id) else {
                    bail!("succeeded node `{}` cannot be removed", node.node_id);
                };
                if next.agent_id != node.agent_id
                    || next.title != node.title
                    || next.depends_on != node.depends_on
                {
                    bail!("succeeded node `{}` cannot be rewritten", node.node_id);
                }
            }
            NodeState::Running => {
                if cancelled.contains(&node.node_id) {
                    continue;
                }
                let Some(next) = desired.get(&node.node_id) else {
                    bail!(
                        "running node `{}` cannot be omitted without explicit cancellation",
                        node.node_id
                    );
                };
                if next.agent_id != node.agent_id || next.depends_on != node.depends_on {
                    bail!(
                        "running node `{}` cannot be rewritten without explicit cancellation",
                        node.node_id
                    );
                }
            }
            _ => {}
        }
    }
    for node_id in cancelled {
        let Some(node) = current.iter().find(|n| n.node_id == **node_id) else {
            continue;
        };
        if node.state != NodeState::Running {
            bail!("only running nodes can be cancelled during revision");
        }
    }
    Ok(())
}

fn persist_desired_graph(
    tx: &rusqlite::Transaction<'_>,
    plan_run_id: &PlanRunId,
    current: &[PlanNodeSnapshot],
    desired: &HashMap<&NodeId, &NewPlanNode>,
    cancelled: &HashSet<&NodeId>,
) -> Result<()> {
    let current_map: HashMap<&NodeId, &PlanNodeSnapshot> =
        current.iter().map(|n| (&n.node_id, n)).collect();
    for node in current {
        if desired.contains_key(&node.node_id) {
            continue;
        }
        if node.state == NodeState::Succeeded {
            bail!("succeeded node `{}` cannot be removed", node.node_id);
        }
        if node.state == NodeState::Running && !cancelled.contains(&node.node_id) {
            bail!(
                "running node `{}` cannot be omitted without explicit cancellation",
                node.node_id
            );
        }
        tx.execute(
            "DELETE FROM plan_nodes WHERE plan_run_id = ?1 AND node_id = ?2",
            params![plan_run_id, node.node_id],
        )?;
    }
    for next in desired.values() {
        match current_map.get(&next.node_id) {
            Some(existing) => update_existing_node(tx, plan_run_id, existing, next, cancelled)?,
            None => insert_new_node(tx, plan_run_id, next)?,
        }
    }
    Ok(())
}

fn update_existing_node(
    tx: &rusqlite::Transaction<'_>,
    plan_run_id: &PlanRunId,
    existing: &PlanNodeSnapshot,
    next: &NewPlanNode,
    cancelled: &HashSet<&NodeId>,
) -> Result<()> {
    if existing.state == NodeState::Succeeded {
        return Ok(());
    }
    if existing.state == NodeState::Running && !cancelled.contains(&existing.node_id) {
        return Ok(());
    }
    if existing.state == NodeState::Cancelled || cancelled.contains(&existing.node_id) {
        return Ok(());
    }
    let identity_changed =
        existing.agent_id != next.agent_id || existing.depends_on != next.depends_on;
    let keep_failed = existing.state == NodeState::Failed && !identity_changed;
    let state = if keep_failed {
        NodeState::Failed
    } else {
        NodeState::Blocked
    };
    tx.execute(
        "UPDATE plan_nodes
         SET phase = ?1, agent_id = ?2, title = ?3, detail = ?4, artifact = ?5,
             depends_on_json = ?6, state = ?7, ancestry_json = ?8
         WHERE plan_run_id = ?9 AND node_id = ?10",
        params![
            next.phase,
            next.agent_id,
            next.title,
            next.detail,
            next.artifact,
            serde_json::to_string(&next.depends_on)?,
            state,
            serde_json::to_string(&next.ancestry)?,
            plan_run_id,
            next.node_id
        ],
    )?;
    if identity_changed {
        tx.execute(
            "UPDATE plan_nodes
             SET attempt_id = NULL, child_thread_id = NULL, child_run_id = NULL
             WHERE plan_run_id = ?1 AND node_id = ?2",
            params![plan_run_id, next.node_id],
        )?;
    }
    Ok(())
}

fn insert_new_node(
    tx: &rusqlite::Transaction<'_>,
    plan_run_id: &PlanRunId,
    node: &NewPlanNode,
) -> Result<()> {
    tx.execute(
        "INSERT INTO plan_nodes (
            plan_run_id, node_id, phase, agent_id, title, detail, artifact,
            depends_on_json, state, child_thread_id, child_run_id, attempt_id,
            depth, ancestry_json
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'blocked', NULL, NULL, NULL, ?9, ?10)",
        params![
            plan_run_id,
            node.node_id,
            node.phase,
            node.agent_id,
            node.title,
            node.detail,
            node.artifact,
            serde_json::to_string(&node.depends_on)?,
            node.depth as i64,
            serde_json::to_string(&node.ancestry)?
        ],
    )?;
    Ok(())
}

fn invalidate_stale_successes(
    tx: &rusqlite::Transaction<'_>,
    plan_run_id: &PlanRunId,
) -> Result<()> {
    loop {
        let nodes = load_nodes_tx(tx, plan_run_id)?;
        let succeeded: HashSet<&NodeId> = nodes
            .iter()
            .filter(|n| n.state == NodeState::Succeeded)
            .map(|n| &n.node_id)
            .collect();
        let mut stale = Vec::new();
        for node in &nodes {
            if node.state != NodeState::Succeeded {
                continue;
            }
            if node.depends_on.iter().any(|dep| !succeeded.contains(dep)) {
                stale.push(node.node_id.clone());
            }
        }
        if stale.is_empty() {
            break;
        }
        for node_id in stale {
            tx.execute(
                "UPDATE plan_nodes
                 SET state = 'blocked', attempt_id = NULL, child_thread_id = NULL, child_run_id = NULL
                 WHERE plan_run_id = ?1 AND node_id = ?2 AND state = 'succeeded'",
                params![plan_run_id, node_id],
            )?;
        }
    }
    Ok(())
}

fn cancel_running_node(
    tx: &rusqlite::Transaction<'_>,
    plan_run_id: &PlanRunId,
    node_id: &NodeId,
    now: &str,
) -> Result<Vec<RunId>> {
    let mut stmt = tx.prepare(
        "SELECT id, child_run_id FROM plan_attempts
         WHERE plan_run_id = ?1 AND node_id = ?2 AND state IN ('claimed', 'running')",
    )?;
    let rows: Vec<(AttemptId, Option<RunId>)> = stmt
        .query_map(params![plan_run_id, node_id], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<std::result::Result<_, _>>()?;
    let mut child_run_ids = Vec::new();
    for (attempt_id, child_run_id) in rows {
        tx.execute(
            "UPDATE plan_attempts SET state = 'cancelled', finished_at = ?1
             WHERE id = ?2 AND state IN ('claimed', 'running')",
            params![now, attempt_id],
        )?;
        if let Some(run_id) = child_run_id {
            child_run_ids.push(run_id);
        }
    }
    tx.execute(
        "UPDATE plan_nodes SET state = 'cancelled'
         WHERE plan_run_id = ?1 AND node_id = ?2 AND state = 'running'",
        params![plan_run_id, node_id],
    )?;
    Ok(child_run_ids)
}

fn load_nodes_tx(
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
