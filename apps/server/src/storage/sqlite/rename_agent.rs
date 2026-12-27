//! An agent gets another id: every row that names it, in one transaction.

use std::collections::HashMap;

use anyhow::{Result, ensure};
use rusqlite::{Connection, params};
use tracing::warn;

use super::{Storage, ensure_agent_row, now_rfc3339, resolve_agent_row};
use crate::types::{AgentId, SpaceId};

/// Why an agent keeps its id for now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentBusy {
    /// It has a turn that has not ended, or a workflow that has not ended has a step for it.
    Working,
    /// It proposed a change to its own files that the owner has not answered.
    ProposalPending,
}

/// The columns that hold the plain id of an agent, with no row that they must point at.
const AGENT_COLUMNS: [(&str, &str); 5] = [
    ("space_agent_links", "agent_id"),
    ("usage_records", "agent_id"),
    ("proposals", "agent_id"),
    ("proposal_notices", "agent_id"),
    ("task_changes", "actor"),
];

impl Storage {
    /// Whether an agent of the space has or had this id: a deleted one keeps its row and its chats.
    pub fn has_agent_row(&self, space_id: &SpaceId, agent_id: &AgentId) -> Result<bool> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        Ok(resolve_agent_row(&conn, space_id, agent_id)?.is_some())
    }

    /// Gives an agent another id, or says why it cannot now and changes nothing. `move_folder` runs
    /// last before the commit: if it fails, the rows stay as they were.
    ///
    /// `approvals` maps the hash of every workflow file of the space to its hash with the new id in
    /// it. An approval of other content ends if the agent is in it, so no content that the owner
    /// did not read becomes an approved one.
    pub fn rename_agent(
        &self,
        space_id: &SpaceId,
        from: &AgentId,
        to: &AgentId,
        name: &str,
        approvals: &HashMap<String, String>,
        move_folder: impl FnOnce() -> std::io::Result<()>,
    ) -> Result<Option<AgentBusy>> {
        let from = from.without_space(space_id);
        // The old row is deleted below, and with it all that still points at it.
        ensure!(from != to.without_space(space_id), "`{from}` is its id");
        let scoped = format!("{space_id}:{from}");
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        on_disk(&conn, || {
            let tx = conn.unchecked_transaction()?;
            if let Some(busy) = busy_with(&tx, space_id, &from, &scoped)? {
                return Ok(Some(busy));
            }
            let row_id = ensure_agent_row(&tx, space_id, to, name, &now_rfc3339())?;
            // Before the old row goes, or its chats and turns would go with it.
            for table in ["threads", "runs"] {
                tx.execute(
                    &format!(
                        "UPDATE {table} SET agent_id = ?4
                         WHERE space_id = ?1 AND agent_id IN (?2, ?3)"
                    ),
                    params![space_id, from, scoped, row_id],
                )?;
            }
            tx.execute(
                "DELETE FROM agents WHERE space_id = ?1 AND id IN (?2, ?3)",
                params![space_id, from, scoped],
            )?;
            for (table, column) in AGENT_COLUMNS {
                tx.execute(
                    &format!(
                        "UPDATE OR REPLACE {table} SET {column} = ?4
                         WHERE space_id = ?1 AND {column} IN (?2, ?3)"
                    ),
                    params![space_id, from, scoped, to],
                )?;
            }
            tx.execute(
                "UPDATE spaces SET main_agent_id = ?4 WHERE id = ?1 AND main_agent_id IN (?2, ?3)",
                params![space_id, from, scoped, to],
            )?;
            rename_in_subscriptions(&tx, space_id, &from, &scoped, to, approvals)?;
            move_folder()?;
            tx.commit()?;
            Ok(None)
        })
    }
}

/// Runs a transaction whose commit waits for the disk, which the others do not: without power the
/// moved folder would stay, and the rows would have the old id again.
fn on_disk<T>(conn: &Connection, transaction: impl FnOnce() -> Result<T>) -> Result<T> {
    conn.pragma_update(None, "synchronous", "FULL")?;
    let result = transaction();
    // The transaction has ended, so this cannot undo it: the next ones are only slower.
    if let Err(err) = conn.pragma_update(None, "synchronous", "NORMAL") {
        warn!(%err, "every commit goes on waiting for the disk");
    }
    result
}

fn busy_with(
    conn: &Connection,
    space_id: &SpaceId,
    agent_id: &AgentId,
    scoped: &str,
) -> Result<Option<AgentBusy>> {
    let exists = |sql: &str| {
        conn.query_row(
            &format!("SELECT EXISTS ({sql})"),
            params![space_id, agent_id, scoped],
            |row| row.get::<_, bool>(0),
        )
    };
    let has_turn = exists(
        "SELECT 1 FROM runs WHERE space_id = ?1 AND agent_id IN (?2, ?3) AND outcome IS NULL",
    )?;
    if has_turn || has_workflow_step(conn, space_id, agent_id)? {
        return Ok(Some(AgentBusy::Working));
    }
    let has_proposal = exists(
        "SELECT 1 FROM proposals WHERE space_id = ?1 AND agent_id IN (?2, ?3) AND state = 'pending'",
    )?;
    Ok(has_proposal.then_some(AgentBusy::ProposalPending))
}

/// Whether a workflow that has not ended has a step for the agent. The tables are the engine's own
/// and are only read here, in the transaction that renames. A server that runs no workflows has
/// none. An `origin` is a chat, or `event:` and a chat.
fn has_workflow_step(conn: &Connection, space_id: &SpaceId, agent_id: &AgentId) -> Result<bool> {
    let has_engine: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE name = 'workflow_runs')",
        [],
        |row| row.get(0),
    )?;
    if !has_engine {
        return Ok(false);
    }
    Ok(conn.query_row(
        "SELECT EXISTS (
            SELECT 1 FROM workflow_runs r
            JOIN threads t ON r.origin IN (t.id, 'event:' || t.id)
            WHERE r.state = 'running' AND t.space_id = ?1 AND EXISTS (
                SELECT 1 FROM json_each(r.definition_json, '$.steps') step
                WHERE json_extract(step.value, '$.with.agent') = ?2))",
        params![space_id, agent_id],
        |row| row.get(0),
    )?)
}

fn rename_in_subscriptions(
    conn: &Connection,
    space_id: &SpaceId,
    from: &AgentId,
    scoped: &str,
    to: &AgentId,
    approvals: &HashMap<String, String>,
) -> Result<()> {
    let subscriptions = conn
        .prepare(
            "SELECT rowid, agent_id, approved_sha256, agents FROM event_subscriptions
             WHERE space_id = ?1 AND (agent_id IN (?2, ?3)
                OR EXISTS (SELECT 1 FROM json_each(agents) WHERE value IN (?2, ?3)))",
        )?
        .query_map(params![space_id, from, scoped], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, AgentId>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let renamed = |id: AgentId| {
        if id == *from || id.as_str() == scoped {
            to.clone()
        } else {
            id
        }
    };
    for (row, agent_id, approved, agents) in subscriptions {
        let agents: Vec<AgentId> = serde_json::from_str(&agents)?;
        let agents: Vec<AgentId> = agents.into_iter().map(renamed).collect();
        conn.execute(
            "UPDATE event_subscriptions SET agent_id = ?2, approved_sha256 = ?3, agents = ?4
             WHERE rowid = ?1",
            params![
                row,
                renamed(agent_id),
                approvals.get(&approved).map_or("", String::as_str),
                serde_json::to_string(&agents)?
            ],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use anyhow::bail;

    use super::*;

    #[test]
    fn only_the_given_transaction_waits_for_the_disk() {
        let conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "synchronous", "NORMAL").unwrap();
        // 1 is NORMAL and 2 is FULL.
        let level =
            || -> Result<i64> { Ok(conn.query_row("PRAGMA synchronous", [], |row| row.get(0))?) };
        assert_eq!(on_disk(&conn, level).unwrap(), 2);
        assert_eq!(level().unwrap(), 1);
        let failed: Result<()> = on_disk(&conn, || {
            let _tx = conn.unchecked_transaction()?;
            bail!("the folder did not move")
        });
        assert!(failed.is_err());
        assert_eq!(level().unwrap(), 1);
    }
}
