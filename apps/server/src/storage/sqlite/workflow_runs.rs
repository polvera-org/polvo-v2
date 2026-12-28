//! What Polvo's transactions ask about the workflow runs that have not ended. The tables are the
//! engine's own and are only read here. A server that runs no workflows has none.

use rusqlite::{Connection, params};

use crate::types::{AgentId, SpaceId, ThreadId};

/// Whether a workflow that has not ended belongs to the chat: the chat started it, or an event of
/// the chat did.
pub(super) fn has_running_workflow(
    conn: &Connection,
    thread_id: &ThreadId,
) -> rusqlite::Result<bool> {
    if !has_engine(conn)? {
        return Ok(false);
    }
    conn.query_row(
        "SELECT EXISTS (
            SELECT 1 FROM workflow_runs
            WHERE state = 'running' AND origin IN (?1, 'event:' || ?1))",
        params![thread_id],
        |row| row.get(0),
    )
}

/// Whether a workflow that has not ended has a step for the agent.
pub(super) fn has_workflow_step(
    conn: &Connection,
    space_id: &SpaceId,
    agent_id: &AgentId,
) -> rusqlite::Result<bool> {
    if !has_engine(conn)? {
        return Ok(false);
    }
    conn.query_row(
        "SELECT EXISTS (
            SELECT 1 FROM workflow_runs r
            JOIN threads t ON r.origin IN (t.id, 'event:' || t.id)
            WHERE r.state = 'running' AND t.space_id = ?1 AND EXISTS (
                SELECT 1 FROM json_each(r.definition_json, '$.steps') step
                WHERE json_extract(step.value, '$.with.agent') = ?2))",
        params![space_id, agent_id],
        |row| row.get(0),
    )
}

fn has_engine(conn: &Connection) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE name = 'workflow_runs')",
        [],
        |row| row.get(0),
    )
}
