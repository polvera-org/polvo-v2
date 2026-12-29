//! An agent goes only when no running workflow needs it, and a step of a workflow starts no turn
//! for an agent that went. Both look under the connection's lock: a run that is saved too late for
//! the delete to see it asks for its agent after the folder is gone.

use std::path::Path;

use anyhow::Result;
use rusqlite::params;

use super::Storage;
use super::workflow_runs::chat_of_workflow_with;
use crate::types::{AgentId, SpaceId, ThreadId};

impl Storage {
    /// Calls `remove`, which takes the agent's folder away, unless a workflow that has not ended
    /// has a step for the agent or belongs to one of its chats. `Err` is the chat of such a
    /// workflow, and then nothing is called.
    pub fn unless_a_workflow_needs<T>(
        &self,
        space_id: &SpaceId,
        agent_id: &AgentId,
        remove: impl FnOnce() -> T,
    ) -> Result<std::result::Result<T, ThreadId>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        Ok(
            match chat_of_workflow_with(&conn, space_id, agent_id, true)? {
                Some(chat) => Err(chat),
                None => Ok(remove()),
            },
        )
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
