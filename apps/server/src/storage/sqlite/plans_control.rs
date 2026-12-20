use anyhow::Result;
use rusqlite::params;

use super::plans::change_plan;
use super::plans_finish::{finish_attempt_tx, query_attempts};
use super::{Storage, now_rfc3339};
use crate::storage::plan_rules;
use crate::types::{
    AttemptState, CancelPlanResult, NodeId, PlanAttemptRecord, PlanRunId, PlanRunSnapshot, RunId,
    SpaceId,
};

impl Storage {
    pub fn cancel_plan_run(
        &self,
        space_id: &SpaceId,
        plan_run_id: &PlanRunId,
    ) -> Result<CancelPlanResult> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();
        let snapshot = change_plan(&tx, space_id, plan_run_id, &now, |plan| {
            plan_rules::cancel(plan);
            Ok(())
        })?;
        let child_run_ids = cancel_attempts(&tx, plan_run_id, None, &now)?;
        self.commit_plan(tx, space_id)?;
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
        let attempts = tx.query_row(
            "SELECT COUNT(*) FROM plan_attempts WHERE plan_run_id = ?1 AND node_id = ?2",
            params![plan_run_id, node_id],
            |row| row.get(0),
        )?;
        let plan = change_plan(&tx, space_id, plan_run_id, &now_rfc3339(), |plan| {
            plan_rules::retry(plan, node_id, expected_graph_revision, attempts)
        })?;
        self.commit_plan(tx, space_id)?;
        Ok(plan)
    }

    /// Ends the tries that were active when the server stopped.
    pub fn reconcile_interrupted_plan_attempts(&self) -> Result<Vec<PlanAttemptRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();
        let finished = query_attempts(&tx, "state IN ('claimed', 'running')", [])?
            .into_iter()
            .map(|attempt| {
                finish_attempt_tx(
                    &tx,
                    attempt,
                    AttemptState::Interrupted,
                    "server_restarted",
                    &now,
                )
            })
            .collect::<Result<_>>()?;
        tx.commit()?;
        Ok(finished)
    }
}

/// Cancels the active tries of one step, or of the whole plan. Returns the runs to stop.
pub(super) fn cancel_attempts(
    tx: &rusqlite::Transaction<'_>,
    plan_run_id: &PlanRunId,
    node_id: Option<&NodeId>,
    now: &str,
) -> Result<Vec<RunId>> {
    let mut stmt = tx.prepare(
        "UPDATE plan_attempts SET state = 'cancelled', finished_at = ?1
         WHERE plan_run_id = ?2 AND (?3 IS NULL OR node_id = ?3) AND state IN ('claimed', 'running')
         RETURNING child_run_id",
    )?;
    let runs = stmt
        .query_map(params![now, plan_run_id, node_id], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<Option<RunId>>>>()?;
    Ok(runs.into_iter().flatten().collect())
}
