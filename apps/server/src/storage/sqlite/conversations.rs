//! The chats of conversations in other services. Such a chat never exists without a message
//! from outside, so it is an outside chat from its start.

use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use serde_json::json;

use super::threads::insert_thread;
use super::{Storage, ensure_agent_row, insert_event_tx, now_rfc3339};
use crate::storage::{OutsideMessage, payload_hash};
use crate::types::{AgentId, EventEnvelope, ExtensionId, MessageRole, RunId, SpaceId, ThreadId};

/// The id of the message that an event brings to a chat: the same event has the same one.
pub fn outside_message_id(thread_id: &ThreadId, service: &ExtensionId, event_id: &str) -> String {
    let hash = payload_hash(&(thread_id, service, event_id));
    format!("msg_{}", &hash[..32])
}

impl Storage {
    /// Puts a message from outside in the agent's chat of its conversation, and gives that chat.
    /// The first message starts the chat. The same event a second time adds nothing. The message
    /// has no turn yet: the first run that is queued for it takes it over.
    pub fn post_outside_message(
        &self,
        space_id: &SpaceId,
        agent_id: &AgentId,
        message: OutsideMessage<'_>,
    ) -> Result<ThreadId> {
        let OutsideMessage {
            source,
            conversation,
            event_id,
            title,
            text,
        } = message;
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();
        let db_agent_id = ensure_agent_row(&tx, space_id, agent_id, agent_id.as_str(), &now)?;
        let key = params![space_id, db_agent_id, source.service, conversation];
        let known: Option<ThreadId> = tx
            .query_row(
                "SELECT id FROM threads WHERE space_id = ?1 AND agent_id = ?2
                 AND service = ?3 AND conversation = ?4",
                key,
                |row| row.get(0),
            )
            .optional()?;
        let is_new = known.is_none();
        let thread_id = match known {
            Some(id) => id,
            None => {
                let now = now.clone();
                let thread = insert_thread(&tx, space_id, agent_id, &db_agent_id, title, now)?;
                tx.execute(
                    "UPDATE threads SET service = ?2, conversation = ?3 WHERE id = ?1",
                    params![thread.id, source.service, conversation],
                )?;
                thread.id
            }
        };
        let id = outside_message_id(&thread_id, &source.service, event_id);
        let role = MessageRole::Outside;
        let added = tx.execute(
            "INSERT INTO messages (id, space_id, thread_id, role, text, status, created_at,
                                   updated_at, source_service, source_sender)
             VALUES (?1, ?2, ?3, ?4, ?5, 'completed', ?6, ?6, ?7, ?8)
             ON CONFLICT(id) DO NOTHING",
            params![
                id,
                space_id,
                thread_id,
                role,
                text,
                now,
                source.service,
                source.sender
            ],
        )?;
        let mut events = Vec::new();
        if added == 1 {
            tx.execute(
                "UPDATE threads SET updated_at = ?1 WHERE id = ?2",
                params![now, thread_id],
            )?;
            let data = json!({
                "message_id": id, "role": role, "source": source, "text": text,
                "status": "completed"
            });
            let kind = "message.created";
            events.push(insert_event_tx(
                &tx, space_id, &thread_id, None, kind, &data, &now,
            )?);
        }
        if is_new {
            // Open pages load the chats of the agents again.
            events.push(EventEnvelope::change(space_id, "agents.changed"));
        }
        tx.commit()?;
        events
            .into_iter()
            .for_each(|event| self.event_streams.publish(event));
        Ok(thread_id)
    }

    /// Where the transcript draws a message that [`Storage::post_outside_message`] wrote: at its
    /// turn, or under its own id while it has none. `None` when it is not there.
    pub fn place_of_outside_message(&self, message_id: &str) -> Result<Option<RunId>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let place = conn
            .query_row(
                "SELECT COALESCE(run_id, id) FROM messages WHERE id = ?1",
                params![message_id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(place)
    }
}
