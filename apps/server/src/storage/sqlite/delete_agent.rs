//! An agent goes only when nothing works with it: no turn of it, whose files are saved into its
//! folder when it ends, and no running workflow that needs it. A step of a workflow starts no turn
//! for an agent that went. Both look under the connection's lock: a turn or a run that is saved too
//! late for the delete to see it asks for its agent after `agent.yaml` is gone.

use std::path::Path;

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};

use super::Storage;
use super::workflow_runs::chat_of_workflow_with;
use crate::types::{AgentId, SpaceId, ThreadId};

/// Why an agent is not deleted now, with the chat where that can be seen and stopped.
#[derive(Debug)]
pub enum AgentInUse {
    /// A workflow that has not ended has a step for the agent, or belongs to one of its chats.
    Workflow(ThreadId),
    /// A turn of the agent has not ended.
    Turn(ThreadId),
}

impl Storage {
    /// Calls `remove`, which takes the agent's `agent.yaml` away, unless the agent is in use, and
    /// then nothing is called. No turn starts and no step looks for the agent while it runs.
    pub fn unless_in_use<T>(
        &self,
        space_id: &SpaceId,
        agent_id: &AgentId,
        remove: impl FnOnce() -> T,
    ) -> Result<std::result::Result<T, AgentInUse>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        // The workflow first: stopping only the turn of its step would not be enough.
        if let Some(chat) = chat_of_workflow_with(&conn, space_id, agent_id, true)? {
            return Ok(Err(AgentInUse::Workflow(chat)));
        }
        Ok(match chat_of_turn_of(&conn, space_id, agent_id)? {
            Some(chat) => Err(AgentInUse::Turn(chat)),
            None => Ok(remove()),
        })
    }

    /// An agent that a step's turn needs and that the space does not have: the agent of the
    /// run's chat, or the teammate that the step names.
    pub fn missing_agent_of_step(
        &self,
        space_id: &SpaceId,
        chat: &ThreadId,
        teammate: Option<&AgentId>,
    ) -> Result<Option<AgentId>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let (root, of_chat): (String, AgentId) = conn.query_row(
            "SELECT s.root_path, t.agent_id FROM threads t JOIN spaces s ON s.id = t.space_id
             WHERE t.id = ?1 AND t.space_id = ?2",
            params![chat, space_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        // A space without a folder has no files that say who its agents are.
        if root.is_empty() {
            return Ok(None);
        }
        let agents = Path::new(&root).join("agents");
        Ok([Some(&of_chat), teammate]
            .into_iter()
            .flatten()
            .map(|agent| agent.without_space(space_id))
            .find(|agent| !agents.join(agent.as_str()).join("agent.yaml").is_file()))
    }
}

/// The chat of a turn of the agent that has not ended. A restart ends the turns that it cuts off.
pub(super) fn chat_of_turn_of(
    conn: &Connection,
    space_id: &SpaceId,
    agent_id: &AgentId,
) -> Result<Option<ThreadId>> {
    let plain = agent_id.without_space(space_id);
    // An older row has the space in front of the id.
    let scoped = format!("{space_id}:{plain}");
    Ok(conn
        .query_row(
            "SELECT thread_id FROM runs
             WHERE space_id = ?1 AND agent_id IN (?2, ?3) AND outcome IS NULL LIMIT 1",
            params![space_id, plain, scoped],
            |row| row.get(0),
        )
        .optional()?)
}
