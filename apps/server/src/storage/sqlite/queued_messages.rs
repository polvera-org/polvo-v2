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
    RunId, RunOutcome, SpaceId, ThreadId,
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
                let (queued, event) = insert_queued_tx(&tx, space_id, thread_id, text)?;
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
        event.into_iter().for_each(|event| self.hub.publish(event));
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
        let (_, event) = insert_queued_tx(&tx, space_id, thread_id, text)?;
        tx.commit()?;
        self.hub.publish(event);
        Ok(())
    }

    /// Takes a waiting message out. `None` when it does not wait any more: it was sent or removed.
    pub fn remove_queued(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        id: &QueuedMessageId,
    ) -> Result<Option<QueuedMessage>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let removed = tx
            .query_row(
                "DELETE FROM queued_messages WHERE id = ?1 AND space_id = ?2 AND thread_id = ?3
                 RETURNING id, text, created_at",
                params![id, space_id, thread_id],
                queued_from_row,
            )
            .optional()?;
        let Some(removed) = removed else {
            return Ok(None);
        };
        let event = queue_changed_tx(&tx, space_id, thread_id)?;
        tx.commit()?;
        self.hub.publish(event);
        Ok(Some(removed))
    }

    /// Makes one message of all that waits in a chat and queues its run. `None` when nothing
    /// waits, or when the last turn of the chat did not succeed and `even_after_a_stop` is false:
    /// then the owner decides. A busy chat answers `RunActive`, and its messages go on waiting.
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
        let waiting = list_queued(&tx, space_id, thread_id)?;
        let Some(first) = waiting.first() else {
            return Ok(None);
        };
        if !even_after_a_stop {
            // What holds the queue is a turn that did not succeed while a message waited. Another
            // one that succeeded lets it go. The turn of a message from outside does neither: the
            // owner did not ask for it. Only when it was stopped does it hold the queue, as any
            // stop does. A run that has not ended has no outcome and counts for neither:
            // `enqueue_tx` says that the chat is busy.
            let last: Option<RunOutcome> = tx
                .query_row(
                    "SELECT r.outcome FROM runs r JOIN messages m ON m.id = r.user_message_id
                     WHERE r.space_id = ?1 AND r.thread_id = ?2
                       AND (m.role <> 'outside' OR r.outcome = 'cancelled')
                       AND (r.outcome = 'succeeded' OR r.finished_at >= ?3)
                     ORDER BY r.created_at DESC, r.rowid DESC LIMIT 1",
                    params![space_id, thread_id, first.created_at],
                    |row| row.get(0),
                )
                .optional()?;
            if last.is_some_and(|outcome| outcome != RunOutcome::Succeeded) {
                return Ok(None);
            }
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
        let emptied = queue_changed_tx(&tx, space_id, thread_id)?;
        tx.commit()?;
        // Not left to the turn, which starts later: a message queued meanwhile would be told
        // first, and the empty queue after it.
        let events = std::mem::take(&mut queued.events);
        events
            .into_iter()
            .chain([emptied])
            .for_each(|event| self.hub.publish(event));
        Ok(Some((text, queued)))
    }

    /// What waits in a chat and may go to its running turn, as one message. Nothing for a turn about
    /// something from outside: its reply can go to people outside, and the owner did not write to
    /// them.
    pub fn queue_for_run(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        run_id: &RunId,
    ) -> Result<(Vec<QueuedMessageId>, String)> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let from_outside: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM runs r JOIN messages m ON m.id = r.user_message_id
                            WHERE r.id = ?1 AND m.source_service IS NOT NULL)",
            params![run_id],
            |row| row.get(0),
        )?;
        if from_outside {
            return Ok(Default::default());
        }
        let waiting = list_queued(&conn, space_id, thread_id)?;
        let text = as_one_message(&waiting);
        Ok((
            waiting.into_iter().map(|message| message.id).collect(),
            text,
        ))
    }

    /// Makes one message of a running turn of the queued messages that its agent took, and tells
    /// the open pages.
    pub fn record_steered(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        run_id: &RunId,
        ids: &[QueuedMessageId],
        text: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();
        let message_id = format!("msg_{}", Uuid::new_v4().simple());
        let role = MessageRole::User;
        tx.execute(
            "INSERT INTO messages (id, space_id, thread_id, run_id, role, text, status, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'completed', ?7, ?7)",
            params![message_id, space_id, thread_id, run_id, role, text, now],
        )?;
        for id in ids {
            tx.execute(
                "DELETE FROM queued_messages WHERE id = ?1 AND space_id = ?2 AND thread_id = ?3",
                params![id, space_id, thread_id],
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
        let changed = queue_changed_tx(&tx, space_id, thread_id)?;
        tx.commit()?;
        [created, changed]
            .into_iter()
            .for_each(|event| self.hub.publish(event));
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
}

/// The texts in the order they were written, a blank line apart.
fn as_one_message(waiting: &[QueuedMessage]) -> String {
    let texts = waiting.iter().map(|message| message.text.as_str());
    let texts: Vec<_> = texts.filter(|text| !text.is_empty()).collect();
    texts.join("\n\n")
}

/// What waits in a chat, oldest first.
pub(super) fn list_queued(
    conn: &Connection,
    space_id: &SpaceId,
    thread_id: &ThreadId,
) -> rusqlite::Result<Vec<QueuedMessage>> {
    let mut stmt = conn.prepare(
        "SELECT id, text, created_at FROM queued_messages
         WHERE space_id = ?1 AND thread_id = ?2 ORDER BY created_at ASC, rowid ASC",
    )?;
    let rows = stmt.query_map(params![space_id, thread_id], queued_from_row)?;
    rows.collect()
}

fn queued_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<QueuedMessage> {
    Ok(QueuedMessage {
        id: row.get(0)?,
        text: row.get(1)?,
        created_at: row.get(2)?,
    })
}

fn insert_queued_tx(
    tx: &Connection,
    space_id: &SpaceId,
    thread_id: &ThreadId,
    text: &str,
) -> Result<(QueuedMessage, EventEnvelope)> {
    let queued = QueuedMessage {
        id: format!("queued_{}", Uuid::new_v4().simple()).into(),
        text: text.to_string(),
        created_at: now_rfc3339(),
    };
    tx.execute(
        "INSERT INTO queued_messages (id, space_id, thread_id, text, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![queued.id, space_id, thread_id, text, queued.created_at],
    )?;
    let event = queue_changed_tx(tx, space_id, thread_id)?;
    Ok((queued, event))
}

/// The event that tells open pages all that waits in a chat now. It is not saved: a page that
/// opens later reads the same in the snapshot.
fn queue_changed_tx(
    tx: &Connection,
    space_id: &SpaceId,
    thread_id: &ThreadId,
) -> Result<EventEnvelope> {
    let queued = list_queued(tx, space_id, thread_id)?;
    insert_event_tx(
        tx,
        space_id,
        thread_id,
        None,
        "queue.changed",
        &json!({ "queued": queued }),
        &now_rfc3339(),
    )
}
