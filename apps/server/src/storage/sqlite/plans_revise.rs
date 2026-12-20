use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use super::plans::change_plan;
use super::plans_control::cancel_attempts;
use super::{Storage, now_rfc3339};
use crate::storage::plan_rules;
use crate::types::{PlanRunId, RevisePlanCommit, RevisePlanResult, RunId, SpaceId};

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

    pub fn revise_plan_run(&self, commit: &RevisePlanCommit) -> Result<RevisePlanResult> {
        if let Some(existing) = self.find_plan_revision_by_operation(
            &commit.space_id,
            &commit.plan_run_id,
            &commit.operation_id,
        )? {
            return Ok(replayed_revision(existing));
        }

        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let child_run_ids = match apply_revision_tx(&tx, commit) {
            Ok(ids) => ids,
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
        self.commit_plan(tx, &commit.space_id)?;
        drop(conn);
        let snapshot = self
            .get_plan_run(&commit.space_id, &commit.plan_run_id)?
            .ok_or_else(|| anyhow::anyhow!("revised plan run missing"))?;
        Ok(RevisePlanResult {
            snapshot,
            child_run_ids,
            replayed: false,
        })
    }
}

fn replayed_revision(snapshot: crate::types::PlanRunSnapshot) -> RevisePlanResult {
    RevisePlanResult {
        snapshot,
        child_run_ids: Vec::new(),
        replayed: true,
    }
}

fn is_unique_revision(err: &anyhow::Error) -> bool {
    err.to_string().contains("UNIQUE constraint failed")
}

/// Returns the child runs that the revision cancelled.
fn apply_revision_tx(
    tx: &rusqlite::Transaction<'_>,
    commit: &RevisePlanCommit,
) -> Result<Vec<RunId>> {
    let now = now_rfc3339();
    let plan = change_plan(tx, &commit.space_id, &commit.plan_run_id, &now, |plan| {
        plan_rules::revise(plan, commit)
    })?;
    let mut child_run_ids = Vec::new();
    for node_id in &commit.cancelled_nodes {
        child_run_ids.extend(cancel_attempts(
            tx,
            &commit.plan_run_id,
            Some(node_id),
            &now,
        )?);
    }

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
            plan.graph_revision,
            commit.reason,
            now
        ],
    )?;

    Ok(child_run_ids)
}
