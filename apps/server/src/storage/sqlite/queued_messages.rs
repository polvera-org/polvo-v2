//! What the owner sent to a busy chat: rows of `queued_messages`, which become one message of the
//! chat when it is free.
//!
//! Each change tells the open pages what waits now, before the next change can be stored: a page
//! gets these events in the order of the changes.

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;
use uuid::Uuid;

use super::runs::enqueue_tx;
use super::{Storage, insert_event_tx, now_rfc3339};
use crate::storage::{EnqueueSendResult, NewMessage, Sent, StorageError};
use crate::types::{
    API_VERSION, EventEnvelope, MessageRole, QueuedAck, QueuedMessage, QueuedMessageId, RequestId,
    RunId, SpaceId, ThreadId,
};

/// Who writes the command of a queue that is sent. No request of a client can have its id.
const QUEUE_CALLER: &str = "queue";

impl Storage {
    /// Starts a run for a message of the owner, or keeps the message for later when the chat is
    /// busy. Both are one step, so a turn that ends meanwhile cannot miss the message.
    pub fn send_or_queue(
        &self,
        space_id: &SpaceId,
        caller_id: &str,
        request_id: &RequestId,
        thread_id: &ThreadId,
        text: &str,
        payload_hash: &str,
    ) -> std::result::Result<Sent, StorageError> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        // The request was answered before, with a message that waited. One answered with a run is
        // known to `enqueue_tx`.
        let answered: Option<(String, String)> = tx
            .query_row(
                "SELECT payload_hash, response_json FROM commands
                 WHERE space_id = ?1 AND caller_id = ?2 AND request_id = ?3",
                params![space_id, caller_id, request_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        if let Some((hash, json)) = answered
            && hash == payload_hash
            && let Ok(ack) = serde_json::from_str::<QueuedAck>(&json)
        {
            return Ok(Sent::Queued(ack));
        }
        let message = NewMessage {
            role: MessageRole::User,
            from_thread_id: None,
            step_outcome: None,
            delegated_by: None,
            source: None,
            posted_as: None,
            text,
        };
        let sent = enqueue_tx(
            &tx,
            space_id,
            caller_id,
            request_id,
            thread_id,
            message,
            payload_hash,
        );
        let (sent, event) = match sent {
            Ok(started) => (Sent::Started(started), None),
            Err(StorageError::RunActive { .. }) => {
                let (queued, event) = self.insert_queued_tx(&tx, space_id, thread_id, text)?;
                let ack = QueuedAck {
                    v: API_VERSION,
                    space_id: space_id.clone(),
                    request_id: request_id.clone(),
                    queued,
                };
                let ack_json = serde_json::to_string(&ack).context("failed to serialize an ack")?;
                tx.execute(
                    "INSERT INTO commands (space_id, caller_id, request_id, payload_hash, response_json, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![space_id, caller_id, request_id, payload_hash, ack_json, now_rfc3339()],
                )?;
                (Sent::Queued(ack), Some(event))
            }
            Err(err) => return Err(err),
        };
        tx.commit()?;
        // Still the only writer.
        event
            .into_iter()
            .for_each(|event| self.event_streams.publish(event));
        Ok(sent)
    }

    /// Adds a message to what waits in a chat, busy or not. Without a text it only says whether
    /// the chat is there.
    pub fn queue_message(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        text: Option<&str>,
    ) -> std::result::Result<(), StorageError> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let known: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM threads WHERE id = ?1 AND space_id = ?2)",
            params![thread_id, space_id],
            |row| row.get(0),
        )?;
        if !known {
            return Err(StorageError::ThreadNotFound);
        }
        let Some(text) = text else {
            return Ok(());
        };
        let (_, event) = self.insert_queued_tx(&tx, space_id, thread_id, text)?;
        tx.commit()?;
        self.event_streams.publish(event);
        Ok(())
    }

    /// Takes a waiting message out. Not while the running turn is asked to take it: the agent may
    /// already have it.
    pub fn remove_queued(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        id: &QueuedMessageId,
    ) -> std::result::Result<QueuedMessage, StorageError> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let mut waiting = self.list_queued(&tx, space_id, thread_id)?;
        let place = waiting.iter().position(|message| message.id == *id);
        let removed = waiting.remove(place.ok_or(StorageError::QueuedMessageNotFound)?);
        if removed.offered {
            return Err(StorageError::QueuedMessageOffered);
        }
        tx.execute("DELETE FROM queued_messages WHERE id = ?1", params![id])?;
        let event = queue_changed_tx(&tx, space_id, thread_id, &waiting)?;
        tx.commit()?;
        self.event_streams.publish(event);
        Ok(removed)
    }

    /// Makes one message of all that waits in a chat and queues its run. `None` when nothing
    /// waits, or when it waits for the owner after a stop or a failure and `even_after_a_stop` is
    /// false. A busy chat answers `RunActive`, and its messages go on waiting.
    /// Returns the text for the agent with the run, whose events are already published: the new
    /// message, its run, and a queue that is empty.
    pub fn send_queue(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        even_after_a_stop: bool,
    ) -> std::result::Result<Option<(String, EnqueueSendResult)>, StorageError> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let waiting = self.list_queued(&tx, space_id, thread_id)?;
        let (Some(first), Some(newest)) = (waiting.first(), waiting.last()) else {
            return Ok(None);
        };
        if !even_after_a_stop && is_held(&tx, space_id, thread_id, newest)? {
            return Ok(None);
        }
        let text = as_one_message(&waiting);
        let message = NewMessage {
            role: MessageRole::User,
            from_thread_id: None,
            step_outcome: None,
            delegated_by: None,
            source: None,
            posted_as: None,
            text: &text,
        };
        let request_id = format!("queue:{}", first.id).into();
        let mut queued = enqueue_tx(
            &tx,
            space_id,
            QUEUE_CALLER,
            &request_id,
            thread_id,
            message,
            &crate::storage::payload_hash(&text),
        )?;
        tx.execute(
            "DELETE FROM queued_messages WHERE space_id = ?1 AND thread_id = ?2",
            params![space_id, thread_id],
        )?;
        let emptied = queue_changed_tx(&tx, space_id, thread_id, &[])?;
        tx.commit()?;
        // Not left to the turn, which starts later: a message queued meanwhile would be told
        // first, and the empty queue after it.
        let events = std::mem::take(&mut queued.events);
        events
            .into_iter()
            .chain([emptied])
            .for_each(|event| self.event_streams.publish(event));
        Ok(Some((text, queued)))
    }

    /// Offers all that waits in a chat to its running turn, and gives it as one message. Until
    /// [`Storage::record_steered`] or [`Storage::end_offer`] nobody can take it out. `None` when
    /// nothing waits, when it waits for the owner after a stop or a failure, or when the last reply
    /// of the turn is for somebody else, who would get the answer to the owner instead: whoever gave
    /// the turn its task, or people outside. Nor is a command such as `/compact` offered: Claude Code
    /// runs it only after the turn, and does not repeat its text, which would say that it has it.
    pub fn offer_queue(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        run_id: &RunId,
    ) -> Result<Option<String>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let mut waiting = self.list_queued(&tx, space_id, thread_id)?;
        let text = as_one_message(&waiting);
        let Some(newest) = waiting.last() else {
            return Ok(None);
        };
        if text.is_empty() || text.starts_with('/') {
            return Ok(None);
        }
        // A task has no outcome; the result of one has.
        let replies_to_another: bool = tx.query_row(
            "SELECT m.role = 'outside' OR (m.role = 'teammate' AND m.step_outcome IS NULL)
             FROM runs r JOIN messages m ON m.id = r.user_message_id WHERE r.id = ?1",
            params![run_id],
            |row| row.get(0),
        )?;
        if replies_to_another || is_held(&tx, space_id, thread_id, newest)? {
            return Ok(None);
        }
        waiting.iter_mut().for_each(|m| m.offered = true);
        let event = queue_changed_tx(&tx, space_id, thread_id, &waiting)?;
        // Held over the commit: a page that already reads this change also reads the marks.
        let mut offered = self.offered.lock().expect("offered mutex poisoned");
        tx.commit()?;
        offered.extend(waiting.into_iter().map(|message| message.id));
        drop(offered);
        self.event_streams.publish(event);
        Ok(Some(text))
    }

    /// The turn did not take what it was offered: that goes on waiting, as before.
    pub fn end_offer(&self, space_id: &SpaceId, thread_id: &ThreadId) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let mut waiting = self.list_queued(&tx, space_id, thread_id)?;
        if !waiting.iter().any(|message| message.offered) {
            return Ok(());
        }
        self.forget_offered(&waiting);
        waiting.iter_mut().for_each(|m| m.offered = false);
        let event = queue_changed_tx(&tx, space_id, thread_id, &waiting)?;
        tx.commit()?;
        self.event_streams.publish(event);
        Ok(())
    }

    /// Makes one message of a running turn of what it was offered and its agent took, and tells the
    /// open pages.
    pub fn record_steered(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        run_id: &RunId,
        text: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let waiting = self.list_queued(&tx, space_id, thread_id)?;
        let (taken, waiting): (Vec<_>, Vec<_>) = waiting.into_iter().partition(|m| m.offered);
        // The chat puts its rows in order by their time, to the millisecond. A message with the
        // time of the tool call before it would stand above that call.
        let after_tools: Option<String> = tx.query_row(
            "SELECT strftime('%Y-%m-%dT%H:%M:%fZ', MAX(created_at), '+0.001 seconds')
             FROM events WHERE run_id = ?1 AND kind = 'tool.started'",
            params![run_id],
            |row| row.get(0),
        )?;
        let now = now_rfc3339().max(after_tools.unwrap_or_default());
        let message_id = format!("msg_{}", Uuid::new_v4().simple());
        let role = MessageRole::User;
        tx.execute(
            "INSERT INTO messages (id, space_id, thread_id, run_id, role, text, status, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'completed', ?7, ?7)",
            params![message_id, space_id, thread_id, run_id, role, text, now],
        )?;
        for message in &taken {
            tx.execute(
                "DELETE FROM queued_messages WHERE id = ?1",
                params![message.id],
            )?;
        }
        let created = insert_event_tx(
            &tx,
            space_id,
            thread_id,
            Some(run_id),
            "message.created",
            &json!({
                "message_id": message_id,
                "role": role,
                "text": text,
                "status": "completed"
            }),
            &now,
        )?;
        let changed = queue_changed_tx(&tx, space_id, thread_id, &waiting)?;
        tx.commit()?;
        self.forget_offered(&taken);
        [created, changed]
            .into_iter()
            .for_each(|event| self.event_streams.publish(event));
        Ok(())
    }

    /// The chats of a space in which a message waits.
    pub fn threads_with_queue(&self, space_id: &SpaceId) -> Result<Vec<ThreadId>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let mut stmt =
            conn.prepare("SELECT DISTINCT thread_id FROM queued_messages WHERE space_id = ?1")?;
        let rows = stmt.query_map(params![space_id], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What waits in a chat, oldest first.
    pub(super) fn list_queued(
        &self,
        conn: &Connection,
        space_id: &SpaceId,
        thread_id: &ThreadId,
    ) -> rusqlite::Result<Vec<QueuedMessage>> {
        let mut stmt = conn.prepare(
            "SELECT id, text, created_at FROM queued_messages
             WHERE space_id = ?1 AND thread_id = ?2 ORDER BY created_at ASC, rowid ASC",
        )?;
        let rows = stmt.query_map(params![space_id, thread_id], |row| {
            Ok(QueuedMessage {
                id: row.get(0)?,
                text: row.get(1)?,
                created_at: row.get(2)?,
                offered: false,
            })
        })?;
        let mut waiting: Vec<_> = rows.collect::<rusqlite::Result<_>>()?;
        // After the rows, so that the marks are never older than they are.
        let offered = self.offered.lock().expect("offered mutex poisoned");
        for message in &mut waiting {
            message.offered = offered.contains(&message.id);
        }
        Ok(waiting)
    }

    fn insert_queued_tx(
        &self,
        tx: &Connection,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        text: &str,
    ) -> Result<(QueuedMessage, EventEnvelope)> {
        let queued = QueuedMessage {
            id: format!("queued_{}", Uuid::new_v4().simple()).into(),
            text: text.to_string(),
            created_at: now_rfc3339(),
            offered: false,
        };
        tx.execute(
            "INSERT INTO queued_messages (id, space_id, thread_id, text, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![queued.id, space_id, thread_id, text, queued.created_at],
        )?;
        let waiting = self.list_queued(tx, space_id, thread_id)?;
        let event = queue_changed_tx(tx, space_id, thread_id, &waiting)?;
        Ok((queued, event))
    }

    fn forget_offered(&self, messages: &[QueuedMessage]) {
        let mut offered = self.offered.lock().expect("offered mutex poisoned");
        for message in messages {
            offered.remove(&message.id);
        }
    }
}

/// Whether what waits in a chat waits for the owner: a turn was stopped or failed after the owner's
/// last message there, the newest that waits or one that started a turn. No turn that somebody else
/// started lets it go, however it ends.
fn is_held(
    conn: &Connection,
    space_id: &SpaceId,
    thread_id: &ThreadId,
    newest: &QueuedMessage,
) -> rusqlite::Result<bool> {
    // The turn of a message from outside holds the queue only when it was stopped: its failure is
    // not about the owner. A run that has not ended has no outcome and does not count.
    conn.query_row(
        "SELECT EXISTS (
             SELECT 1 FROM runs r JOIN messages m ON m.id = r.user_message_id
             WHERE r.space_id = ?1 AND r.thread_id = ?2 AND r.outcome <> 'succeeded'
               AND (m.role <> 'outside' OR r.outcome = 'cancelled')
               AND r.finished_at >= MAX(?3, (
                   SELECT IFNULL(MAX(own.created_at), '')
                   FROM runs own JOIN messages said ON said.id = own.user_message_id
                   WHERE own.space_id = ?1 AND own.thread_id = ?2 AND said.role = 'user')))",
        params![space_id, thread_id, newest.created_at],
        |row| row.get(0),
    )
}

/// The texts in the order they were written, a blank line apart.
fn as_one_message(waiting: &[QueuedMessage]) -> String {
    let texts = waiting.iter().map(|message| message.text.as_str());
    let texts: Vec<_> = texts.filter(|text| !text.is_empty()).collect();
    texts.join("\n\n")
}

/// The event that tells open pages all that waits in a chat now. It is not saved: a page that
/// opens later reads the same in the snapshot.
fn queue_changed_tx(
    tx: &Connection,
    space_id: &SpaceId,
    thread_id: &ThreadId,
    waiting: &[QueuedMessage],
) -> Result<EventEnvelope> {
    insert_event_tx(
        tx,
        space_id,
        thread_id,
        None,
        "queue.changed",
        &json!({ "queued": waiting }),
        &now_rfc3339(),
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::storage::Storage;

    #[test]
    fn a_taken_message_is_later_than_the_tool_call_before_it() {
        let storage = Storage::open_in_memory().unwrap();
        let (space, thread) = storage.upsert_dev_space("demo", "", "").unwrap();
        let sent = storage.enqueue_send(&space.id, "test", &"r1".into(), &thread, "Build it", "h");
        let run = sent.unwrap().ack.run_id;
        let call = json!({ "tool_call_id": "c1", "name": "bash", "input": {} });
        (storage.record_simple_event(&space.id, &thread, Some(&run), "tool.started", &call))
            .unwrap();
        // As late as a call can be: a time that the clock has not reached.
        let later = "UPDATE events SET created_at = '2999-01-01T00:00:00.999Z'";
        storage.conn.lock().unwrap().execute(later, []).unwrap();

        (storage.record_steered(&space.id, &thread, &run, "In blue")).unwrap();

        let chat = storage.get_thread_snapshot(&space.id, &thread).unwrap();
        let taken = chat.messages.last().unwrap();
        assert_eq!(taken.created_at, "2999-01-01T00:00:01.000Z");
    }
}
