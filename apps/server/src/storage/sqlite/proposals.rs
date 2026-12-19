use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use super::{SqliteStore, now_rfc3339};
use crate::storage::traits::ProposalStore;
use crate::types::{NewProposal, ProposalFileRecord, ProposalRecord, ProposalState};

impl SqliteStore {
    pub fn insert_proposal(&self, proposal: &NewProposal) -> Result<ProposalRecord> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();
        let id = format!("prop_{}", Uuid::new_v4().simple());
        let access_json = serde_json::to_string(&proposal.requested_access)?;
        tx.execute(
            "INSERT INTO proposals
                (id, space_id, agent_id, thread_id, run_id, group_id, state, reason,
                 steer_feedback, requested_access_json, content_hash, created_at, updated_at, resolved_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', ?7, NULL, ?8, ?9, ?10, ?10, NULL)",
            params![
                id,
                proposal.space_id,
                proposal.agent_id,
                proposal.thread_id,
                proposal.run_id,
                proposal.group_id,
                proposal.reason,
                access_json,
                proposal.content_hash,
                now
            ],
        )?;
        for file in &proposal.files {
            tx.execute(
                "INSERT INTO proposal_files (proposal_id, path, base_revision, proposed_bytes, diff_text)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    id,
                    file.path,
                    file.base_revision,
                    file.proposed_bytes,
                    file.diff_text
                ],
            )?;
        }
        tx.commit()?;
        drop(conn);
        self.get_proposal(&proposal.space_id, &id)?
            .ok_or_else(|| anyhow::anyhow!("inserted proposal missing"))
    }

    pub fn get_proposal(
        &self,
        space_id: &str,
        proposal_id: &str,
    ) -> Result<Option<ProposalRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        load_proposal(&conn, space_id, proposal_id)
    }

    pub fn list_proposals(
        &self,
        space_id: &str,
        state: Option<ProposalState>,
        thread_id: Option<&str>,
    ) -> Result<Vec<ProposalRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut sql = String::from("SELECT id FROM proposals WHERE space_id = ?1");
        if state.is_some() {
            sql.push_str(" AND state = ?2");
        }
        if thread_id.is_some() {
            sql.push_str(if state.is_some() {
                " AND thread_id = ?3"
            } else {
                " AND thread_id = ?2"
            });
        }
        sql.push_str(" ORDER BY created_at ASC, id ASC");
        let mut stmt = conn.prepare(&sql)?;
        let ids: Vec<String> = match (state, thread_id) {
            (Some(st), Some(tid)) => stmt
                .query_map(params![space_id, st.as_str(), tid], |row| row.get(0))?
                .collect::<std::result::Result<_, _>>()?,
            (Some(st), None) => stmt
                .query_map(params![space_id, st.as_str()], |row| row.get(0))?
                .collect::<std::result::Result<_, _>>()?,
            (None, Some(tid)) => stmt
                .query_map(params![space_id, tid], |row| row.get(0))?
                .collect::<std::result::Result<_, _>>()?,
            (None, None) => stmt
                .query_map(params![space_id], |row| row.get(0))?
                .collect::<std::result::Result<_, _>>()?,
        };
        let mut out = Vec::new();
        for id in ids {
            if let Some(rec) = load_proposal(&conn, space_id, &id)? {
                out.push(rec);
            }
        }
        Ok(out)
    }

    pub fn find_pending_by_hash(
        &self,
        space_id: &str,
        agent_id: &str,
        content_hash: &str,
    ) -> Result<Option<ProposalRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let id: Option<String> = conn
            .query_row(
                "SELECT id FROM proposals
                 WHERE space_id = ?1 AND agent_id = ?2 AND content_hash = ?3 AND state = 'pending'
                 ORDER BY created_at DESC LIMIT 1",
                params![space_id, agent_id, content_hash],
                |row| row.get(0),
            )
            .optional()?;
        match id {
            Some(id) => load_proposal(&conn, space_id, &id),
            None => Ok(None),
        }
    }

    pub fn supersede_pending_for_paths(
        &self,
        space_id: &str,
        agent_id: &str,
        paths: &[String],
        except_id: Option<&str>,
    ) -> Result<Vec<ProposalRecord>> {
        if paths.is_empty() {
            return Ok(Vec::new());
        }
        let pending = {
            let conn = self.conn.lock().expect("sqlite mutex poisoned");
            let mut stmt = conn.prepare(
                "SELECT DISTINCT p.id FROM proposals p
                 JOIN proposal_files f ON f.proposal_id = p.id
                 WHERE p.space_id = ?1 AND p.agent_id = ?2 AND p.state = 'pending'",
            )?;
            let ids: Vec<String> = stmt
                .query_map(params![space_id, agent_id], |row| row.get(0))?
                .collect::<std::result::Result<_, _>>()?;
            let mut recs = Vec::new();
            for id in ids {
                if except_id == Some(id.as_str()) {
                    continue;
                }
                if let Some(rec) = load_proposal(&conn, space_id, &id)? {
                    recs.push(rec);
                }
            }
            recs
        };
        let mut superseded = Vec::new();
        for rec in pending {
            if rec.files.iter().any(|f| paths.iter().any(|p| p == &f.path)) {
                superseded.push(self.update_proposal_state(
                    space_id,
                    &rec.id,
                    ProposalState::Superseded,
                    None,
                )?);
            }
        }
        Ok(superseded)
    }

    pub fn update_proposal_state(
        &self,
        space_id: &str,
        proposal_id: &str,
        state: ProposalState,
        steer_feedback: Option<&str>,
    ) -> Result<ProposalRecord> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let now = now_rfc3339();
        let resolved = if state == ProposalState::Pending {
            None
        } else {
            Some(now.clone())
        };
        let n = conn.execute(
            "UPDATE proposals
             SET state = ?1, steer_feedback = COALESCE(?2, steer_feedback),
                 updated_at = ?3, resolved_at = COALESCE(?4, resolved_at)
             WHERE id = ?5 AND space_id = ?6",
            params![
                state.as_str(),
                steer_feedback,
                now,
                resolved,
                proposal_id,
                space_id
            ],
        )?;
        if n == 0 {
            bail!("proposal not found");
        }
        load_proposal(&conn, space_id, proposal_id)?
            .ok_or_else(|| anyhow::anyhow!("proposal not found"))
    }
}

fn load_proposal(
    conn: &rusqlite::Connection,
    space_id: &str,
    proposal_id: &str,
) -> Result<Option<ProposalRecord>> {
    let row = conn
        .query_row(
            "SELECT id, space_id, agent_id, thread_id, run_id, group_id, state, reason,
                    steer_feedback, requested_access_json, created_at, updated_at, resolved_at
             FROM proposals WHERE id = ?1 AND space_id = ?2",
            params![proposal_id, space_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, String>(7)?,
                    row.get::<_, Option<String>>(8)?,
                    row.get::<_, String>(9)?,
                    row.get::<_, String>(10)?,
                    row.get::<_, String>(11)?,
                    row.get::<_, Option<String>>(12)?,
                ))
            },
        )
        .optional()?;
    let Some((
        id,
        space_id,
        agent_id,
        thread_id,
        run_id,
        group_id,
        state,
        reason,
        steer_feedback,
        access_json,
        created_at,
        updated_at,
        resolved_at,
    )) = row
    else {
        return Ok(None);
    };
    let files = load_proposal_files(conn, proposal_id)?;
    let requested_access: Vec<String> = serde_json::from_str(&access_json).unwrap_or_default();
    Ok(Some(ProposalRecord {
        id,
        space_id,
        agent_id,
        thread_id,
        run_id,
        group_id,
        state: ProposalState::parse(&state).unwrap_or(ProposalState::Pending),
        reason,
        steer_feedback,
        requested_access,
        files,
        created_at,
        updated_at,
        resolved_at,
    }))
}

fn load_proposal_files(
    conn: &rusqlite::Connection,
    proposal_id: &str,
) -> Result<Vec<ProposalFileRecord>> {
    let mut stmt = conn.prepare(
        "SELECT path, base_revision, proposed_bytes, diff_text
         FROM proposal_files WHERE proposal_id = ?1 ORDER BY path ASC",
    )?;
    let rows = stmt.query_map(params![proposal_id], |row| {
        let bytes: Vec<u8> = row.get(2)?;
        Ok(ProposalFileRecord {
            path: row.get(0)?,
            base_revision: row.get(1)?,
            proposed_text: String::from_utf8_lossy(&bytes).to_string(),
            diff_text: row.get(3)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

impl ProposalStore for SqliteStore {
    fn insert_proposal(&self, proposal: &NewProposal) -> Result<ProposalRecord> {
        SqliteStore::insert_proposal(self, proposal)
    }

    fn get_proposal(&self, space_id: &str, proposal_id: &str) -> Result<Option<ProposalRecord>> {
        SqliteStore::get_proposal(self, space_id, proposal_id)
    }

    fn list_proposals(
        &self,
        space_id: &str,
        state: Option<ProposalState>,
        thread_id: Option<&str>,
    ) -> Result<Vec<ProposalRecord>> {
        SqliteStore::list_proposals(self, space_id, state, thread_id)
    }

    fn find_pending_by_hash(
        &self,
        space_id: &str,
        agent_id: &str,
        content_hash: &str,
    ) -> Result<Option<ProposalRecord>> {
        SqliteStore::find_pending_by_hash(self, space_id, agent_id, content_hash)
    }

    fn supersede_pending_for_paths(
        &self,
        space_id: &str,
        agent_id: &str,
        paths: &[String],
        except_id: Option<&str>,
    ) -> Result<Vec<ProposalRecord>> {
        SqliteStore::supersede_pending_for_paths(self, space_id, agent_id, paths, except_id)
    }

    fn update_proposal_state(
        &self,
        space_id: &str,
        proposal_id: &str,
        state: ProposalState,
        steer_feedback: Option<&str>,
    ) -> Result<ProposalRecord> {
        SqliteStore::update_proposal_state(self, space_id, proposal_id, state, steer_feedback)
    }

    fn insert_proposal_notice(
        &self,
        space_id: &str,
        agent_id: &str,
        thread_id: Option<&str>,
        proposal_id: &str,
        decision: &str,
        feedback: Option<&str>,
    ) -> Result<()> {
        SqliteStore::insert_proposal_notice(
            self,
            space_id,
            agent_id,
            thread_id,
            proposal_id,
            decision,
            feedback,
        )
    }

    fn list_undelivered_proposal_notices(
        &self,
        space_id: &str,
        agent_id: &str,
    ) -> Result<Vec<crate::types::ProposalNotice>> {
        SqliteStore::list_undelivered_proposal_notices(self, space_id, agent_id)
    }

    fn mark_proposal_notices_delivered(&self, ids: &[String]) -> Result<()> {
        SqliteStore::mark_proposal_notices_delivered(self, ids)
    }
}
