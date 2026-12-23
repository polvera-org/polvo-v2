use anyhow::Result;
use rusqlite::params;
use uuid::Uuid;

use super::{Storage, now_rfc3339};
use crate::types::{AgentId, ProposalId, ProposalNotice, SpaceId, ThreadId};

impl Storage {
    pub fn insert_proposal_notice(
        &self,
        space_id: &SpaceId,
        agent_id: &AgentId,
        thread_id: Option<&ThreadId>,
        proposal_id: &ProposalId,
        decision: &str,
        feedback: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let id = format!("pnotice_{}", Uuid::new_v4().simple());
        conn.execute(
            "INSERT INTO proposal_notices
                (id, space_id, agent_id, thread_id, proposal_id, decision, feedback, created_at, delivered_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, NULL)",
            params![
                id,
                space_id,
                agent_id,
                thread_id,
                proposal_id,
                decision,
                feedback,
                now_rfc3339()
            ],
        )?;
        Ok(())
    }

    pub fn list_undelivered_proposal_notices(
        &self,
        space_id: &SpaceId,
        agent_id: &AgentId,
    ) -> Result<Vec<ProposalNotice>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, proposal_id, decision, feedback
             FROM proposal_notices
             WHERE space_id = ?1 AND agent_id = ?2 AND delivered_at IS NULL
             ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map(params![space_id, agent_id], |row| {
            Ok(ProposalNotice {
                id: row.get(0)?,
                proposal_id: row.get(1)?,
                decision: row.get(2)?,
                feedback: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn mark_proposal_notices_delivered(&self, ids: &[String]) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let now = now_rfc3339();
        for id in ids {
            conn.execute(
                "UPDATE proposal_notices SET delivered_at = ?1 WHERE id = ?2 AND delivered_at IS NULL",
                params![now, id],
            )?;
        }
        Ok(())
    }
}
