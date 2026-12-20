use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use serde_json::json;
use uuid::Uuid;

use super::plans::change_plan;
use super::plans_control::cancel_attempts;
use super::{Storage, insert_event_tx, now_rfc3339};
use crate::storage::{StoredReviseResult, plan_rules};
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

    let payload = json!({
        "plan_run_id": commit.plan_run_id,
        "graph_revision": plan.graph_revision,
        "operation_id": commit.operation_id,
        "reason": commit.reason,
        "message": "Plan updated"
    });
    let event = if let Some(thread_id) = plan.parent_thread_id.as_ref() {
        Some(insert_event_tx(
            tx,
            &commit.space_id,
            thread_id,
            plan.parent_run_id.as_ref(),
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
