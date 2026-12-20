use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, params};

use super::plans_claim::refresh_ready_nodes;
use super::plans_finish::refresh_plan_status;
use super::{Storage, now_rfc3339};
use crate::types::{
    AttemptId, AttemptState, CancelPlanResult, MAX_PLAN_ATTEMPTS, NodeId, NodeState,
    PlanAttemptRecord, PlanRunId, PlanRunSnapshot, PlanState, RunId, SpaceId,
};

const ATTEMPT_SELECT: &str = "SELECT id, space_id, plan_run_id, node_id, attempt_number,
            child_thread_id, child_run_id, state, result_summary
     FROM plan_attempts";

impl Storage {
    pub fn list_attempts(
        &self,
        space_id: &SpaceId,
        plan_run_id: &PlanRunId,
    ) -> Result<Vec<PlanAttemptRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(&format!(
            "{ATTEMPT_SELECT} WHERE space_id = ?1 AND plan_run_id = ?2
             ORDER BY claimed_at ASC, attempt_number ASC"
        ))?;
        let rows = stmt.query_map(params![space_id, plan_run_id], map_attempt_row)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn cancel_plan_run(
        &self,
        space_id: &SpaceId,
        plan_run_id: &PlanRunId,
    ) -> Result<CancelPlanResult> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let status: Option<PlanState> = tx
            .query_row(
                "SELECT status FROM plan_runs WHERE id = ?1 AND space_id = ?2",
                params![plan_run_id, space_id],
                |row| row.get(0),
            )
            .optional()?;
        let Some(status) = status else {
            bail!("plan run not found");
        };
        let now = now_rfc3339();
        let mut child_run_ids = Vec::new();
        if status != PlanState::Cancelled {
            child_run_ids = cancel_active_attempts(&tx, plan_run_id, &now)?;
            tx.execute(
                "UPDATE plan_nodes SET state = 'cancelled'
                 WHERE plan_run_id = ?1 AND state IN ('blocked', 'ready', 'running')",
                params![plan_run_id],
            )?;
            tx.execute(
                "UPDATE plan_runs SET status = 'cancelled', updated_at = ?1 WHERE id = ?2",
                params![now, plan_run_id],
            )?;
        }
        tx.commit()?;
        drop(conn);
        let snapshot = self
            .get_plan_run(space_id, plan_run_id)?
            .ok_or_else(|| anyhow::anyhow!("cancelled plan run missing"))?;
        Ok(CancelPlanResult {
            snapshot,
            child_run_ids,
        })
    }

    pub fn retry_plan_node(
        &self,
        space_id: &SpaceId,
        plan_run_id: &PlanRunId,
        node_id: &NodeId,
        expected_graph_revision: Option<u32>,
    ) -> Result<PlanRunSnapshot> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let row: Option<(PlanState, i64)> = tx
            .query_row(
                "SELECT status, graph_revision FROM plan_runs WHERE id = ?1 AND space_id = ?2",
                params![plan_run_id, space_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((status, graph_revision)) = row else {
            bail!("plan run not found");
        };
        if status == PlanState::Cancelled {
            bail!("cancelled plan runs cannot retry nodes");
        }
        if let Some(expected) = expected_graph_revision
            && expected != graph_revision as u32
        {
            bail!("stale graph revision");
        }
        let node_state: Option<NodeState> = tx
            .query_row(
                "SELECT state FROM plan_nodes WHERE plan_run_id = ?1 AND node_id = ?2",
                params![plan_run_id, node_id],
                |row| row.get(0),
            )
            .optional()?;
        let Some(node_state) = node_state else {
            bail!("plan node not found");
        };
        if node_state != NodeState::Failed {
            bail!("only failed nodes can be retried");
        }
        let attempts: i64 = tx.query_row(
            "SELECT COUNT(*) FROM plan_attempts WHERE plan_run_id = ?1 AND node_id = ?2",
            params![plan_run_id, node_id],
            |row| row.get(0),
        )?;
        if attempts >= MAX_PLAN_ATTEMPTS as i64 {
            bail!("retry limit reached");
        }
        tx.execute(
            "UPDATE plan_nodes
             SET state = 'ready', attempt_id = NULL, child_thread_id = NULL, child_run_id = NULL
             WHERE plan_run_id = ?1 AND node_id = ?2",
            params![plan_run_id, node_id],
        )?;
        refresh_ready_nodes(&tx, plan_run_id)?;
        let now = now_rfc3339();
        refresh_plan_status(&tx, plan_run_id, &now)?;
        tx.commit()?;
        drop(conn);
        self.get_plan_run(space_id, plan_run_id)?
            .ok_or_else(|| anyhow::anyhow!("retried plan run missing"))
    }

    pub fn reconcile_interrupted_plan_attempts(&self) -> Result<Vec<PlanAttemptRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let pending: Vec<PlanAttemptRecord> = {
            let mut stmt = tx.prepare(&format!(
                "{ATTEMPT_SELECT} WHERE state IN ('claimed', 'running')"
            ))?;
            let rows = stmt.query_map([], map_attempt_row)?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };
        let now = now_rfc3339();
        for attempt in &pending {
            tx.execute(
                "UPDATE plan_attempts
                 SET state = 'interrupted',
                     result_summary = 'server_restarted',
                     finished_at = ?1
                 WHERE id = ?2 AND state IN ('claimed', 'running')",
                params![now, attempt.id],
            )?;
            tx.execute(
                "UPDATE plan_nodes SET state = 'failed'
                 WHERE plan_run_id = ?1 AND node_id = ?2 AND attempt_id = ?3",
                params![attempt.plan_run_id, attempt.node_id, attempt.id],
            )?;
            refresh_ready_nodes(&tx, &attempt.plan_run_id)?;
            refresh_plan_status(&tx, &attempt.plan_run_id, &now)?;
        }
        tx.commit()?;
        Ok(pending
            .into_iter()
            .map(|mut attempt| {
                attempt.state = AttemptState::Interrupted;
                attempt.result_summary = Some("server_restarted".to_string());
                attempt
            })
            .collect())
    }
}

fn cancel_active_attempts(
    tx: &rusqlite::Transaction<'_>,
    plan_run_id: &PlanRunId,
    now: &str,
) -> Result<Vec<RunId>> {
    let mut stmt = tx.prepare(
        "SELECT id, child_run_id FROM plan_attempts
         WHERE plan_run_id = ?1 AND state IN ('claimed', 'running')",
    )?;
    let rows: Vec<(AttemptId, Option<RunId>)> = stmt
        .query_map(params![plan_run_id], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<std::result::Result<_, _>>()?;
    let mut child_run_ids = Vec::new();
    for (attempt_id, child_run_id) in rows {
        tx.execute(
            "UPDATE plan_attempts
             SET state = 'cancelled', finished_at = ?1
             WHERE id = ?2 AND state IN ('claimed', 'running')",
            params![now, attempt_id],
        )?;
        if let Some(run_id) = child_run_id {
            child_run_ids.push(run_id);
        }
    }
    Ok(child_run_ids)
}

fn map_attempt_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<PlanAttemptRecord> {
    Ok(PlanAttemptRecord {
        id: row.get(0)?,
        space_id: row.get(1)?,
        plan_run_id: row.get(2)?,
        node_id: row.get(3)?,
        attempt_number: row.get::<_, i64>(4)? as u32,
        child_thread_id: row.get(5)?,
        child_run_id: row.get(6)?,
        state: row.get(7)?,
        result_summary: row.get(8)?,
    })
}
