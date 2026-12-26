//! What the owner decided about the events of a connected extension, and who was refused. It is
//! in the database and not in the space, where agents could change it. Every row hangs on the
//! connection, so nothing is saved for an extension that is not connected.

use std::str::FromStr;

use anyhow::Result;
use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::types::Type;
use rusqlite::{OptionalExtension, Row, params};

use super::{Storage, now_rfc3339};
use crate::types::{
    AgentId, EventEnvelope, EventName, EventRules, EventSubscription, ExtensionId, ReceivedEventId,
    RefusedEvent, SenderId, SenderInfo, SpaceId, WorkflowName, one_line,
};

/// How many refused senders a connection keeps, the last ones. Strangers write these rows.
const MAX_REFUSED_SENDERS: usize = 50;
const MAX_PREVIEW_CHARS: usize = 200;
const MAX_ERROR_CHARS: usize = 400;

impl Storage {
    /// Everything that is saved about the events of an extension. None when the space has not
    /// connected it.
    pub fn event_rules(
        &self,
        space_id: &SpaceId,
        extension_id: &ExtensionId,
    ) -> Result<Option<EventRules>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let key = params![space_id, extension_id.as_str()];
        let rules = conn
            .query_row(
                "SELECT open_to_everyone, last_event_at, last_error, paused_until,
                    (SELECT waiting_error FROM received_events e
                     WHERE e.space_id = ?1 AND e.extension_id = ?2
                       AND state <> 'done' AND waiting_error IS NOT NULL
                     ORDER BY id LIMIT 1)
                 FROM extension_connections
                 WHERE space_id = ?1 AND extension_id = ?2 AND connected",
                key,
                |row| {
                    let paused_until: Option<String> = row.get(3)?;
                    Ok(EventRules {
                        subscriptions: Vec::new(),
                        open_to_everyone: row.get(0)?,
                        senders: Vec::new(),
                        last_event_at: row.get(1)?,
                        last_error: row.get(2)?,
                        waiting_error: row.get(4)?,
                        paused_until: paused_until.filter(|until| *until > now_rfc3339()),
                    })
                },
            )
            .optional()?;
        let Some(mut rules) = rules else {
            return Ok(None);
        };
        rules.subscriptions = conn
            .prepare(
                "SELECT event, workflow, agent_id, approved_sha256 FROM event_subscriptions
                 WHERE space_id = ?1 AND extension_id = ?2 ORDER BY event, workflow",
            )?
            .query_map(key, |row| {
                Ok(EventSubscription {
                    event: parsed(row, 0)?,
                    workflow: parsed(row, 1)?,
                    agent_id: row.get(2)?,
                    approved_sha256: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        rules.senders = conn
            .prepare(
                "SELECT sender, allowed, refused_at, event, preview FROM extension_senders
                 WHERE space_id = ?1 AND extension_id = ?2
                 ORDER BY allowed DESC, CASE WHEN allowed THEN NULL ELSE refused_at END DESC, sender",
            )?
            .query_map(key, |row| {
                let refused_at: Option<String> = row.get(2)?;
                let refused = refused_at.map(|at| {
                    Ok::<_, rusqlite::Error>(RefusedEvent {
                        event: parsed(row, 3)?,
                        preview: row.get(4)?,
                        at,
                    })
                });
                Ok(SenderInfo {
                    id: parsed(row, 0)?,
                    allowed: row.get(1)?,
                    refused: refused.transpose()?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Some(rules))
    }

    /// Turns a workflow on for an event, or changes its agent and the content that is approved.
    /// `agents` are all the agents of that content. False when the extension is not connected.
    pub fn save_event_subscription(
        &self,
        space_id: &SpaceId,
        subscription: &EventSubscription,
        agents: &[AgentId],
    ) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let saved = conn.execute(
            "INSERT INTO event_subscriptions
                (space_id, extension_id, event, workflow, agent_id, approved_sha256, agents)
             SELECT space_id, extension_id, ?3, ?4, ?5, ?6, ?7 FROM extension_connections
             WHERE space_id = ?1 AND extension_id = ?2 AND connected
             ON CONFLICT(space_id, extension_id, event, workflow) DO UPDATE SET
                agent_id = excluded.agent_id,
                approved_sha256 = excluded.approved_sha256,
                agents = excluded.agents",
            params![
                space_id,
                subscription.event.extension.as_str(),
                subscription.event.to_string(),
                subscription.workflow.as_str(),
                subscription.agent_id,
                subscription.approved_sha256,
                serde_json::to_string(agents)?
            ],
        )?;
        Ok(saved == 1)
    }

    /// Ends the approval of every workflow with this agent, so that the owner is asked again.
    pub fn end_approvals_with_agent(&self, space_id: &SpaceId, agent_id: &AgentId) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE event_subscriptions SET approved_sha256 = ''
             WHERE space_id = ?1 AND ?2 IN (SELECT value FROM json_each(agents))",
            params![space_id, agent_id],
        )?;
        Ok(())
    }

    /// Turns a workflow off for an event. It may be off already.
    pub fn delete_event_subscription(
        &self,
        space_id: &SpaceId,
        event: &EventName,
        workflow: &WorkflowName,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "DELETE FROM event_subscriptions
             WHERE space_id = ?1 AND extension_id = ?2 AND event = ?3 AND workflow = ?4",
            params![
                space_id,
                event.extension.as_str(),
                event.to_string(),
                workflow.as_str()
            ],
        )?;
        Ok(())
    }

    /// False when the extension is not connected.
    pub fn set_open_to_everyone(
        &self,
        space_id: &SpaceId,
        extension_id: &ExtensionId,
        open: bool,
    ) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let saved = conn.execute(
            "UPDATE extension_connections SET open_to_everyone = ?3
             WHERE space_id = ?1 AND extension_id = ?2 AND connected",
            params![space_id, extension_id.as_str(), open],
        )?;
        Ok(saved == 1)
    }

    /// Puts a sender on the allowlist, also one that was refused. False when the extension is
    /// not connected.
    pub fn allow_sender(
        &self,
        space_id: &SpaceId,
        extension_id: &ExtensionId,
        sender: &SenderId,
    ) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let saved = conn.execute(
            "INSERT INTO extension_senders (space_id, extension_id, sender, allowed)
             SELECT space_id, extension_id, ?3, 1 FROM extension_connections
             WHERE space_id = ?1 AND extension_id = ?2 AND connected
             ON CONFLICT(space_id, extension_id, sender) DO UPDATE SET allowed = 1",
            params![space_id, extension_id.as_str(), sender.as_str()],
        )?;
        Ok(saved == 1)
    }

    /// Takes a sender off the allowlist, or off the list of refused ones.
    pub fn delete_sender(
        &self,
        space_id: &SpaceId,
        extension_id: &ExtensionId,
        sender: &SenderId,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "DELETE FROM extension_senders
             WHERE space_id = ?1 AND extension_id = ?2 AND sender = ?3",
            params![space_id, extension_id.as_str(), sender.as_str()],
        )?;
        Ok(())
    }

    /// The one rule for who may start work: the sender is on the allowlist, or the owner opened
    /// the extension to everyone and `receive` did not mark the event as `restricted`.
    pub fn may_start_work(
        &self,
        space_id: &SpaceId,
        extension_id: &ExtensionId,
        sender: &SenderId,
        restricted: bool,
    ) -> Result<bool> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let may = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM extension_senders
                            WHERE space_id = ?1 AND extension_id = ?2 AND sender = ?3 AND allowed)
                 OR (NOT ?4 AND EXISTS (SELECT 1 FROM extension_connections
                            WHERE space_id = ?1 AND extension_id = ?2 AND open_to_everyone))",
            params![space_id, extension_id.as_str(), sender.as_str(), restricted],
            |row| row.get(0),
        )?;
        Ok(may)
    }

    /// Notes that an event was refused because of its sender, with the start of its text, so that
    /// the owner can allow the sender. Never changes who is allowed.
    pub fn note_refused_sender(
        &self,
        space_id: &SpaceId,
        event: &EventName,
        sender: &SenderId,
        text: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let extension_id = event.extension.as_str();
        let preview: String = one_line(text).chars().take(MAX_PREVIEW_CHARS).collect();
        tx.execute(
            "INSERT INTO extension_senders
                (space_id, extension_id, sender, allowed, event, preview, refused_at)
             SELECT space_id, extension_id, ?3, 0, ?4, ?5, ?6 FROM extension_connections
             WHERE space_id = ?1 AND extension_id = ?2
             ON CONFLICT(space_id, extension_id, sender) DO UPDATE SET
                event = excluded.event,
                preview = excluded.preview,
                refused_at = excluded.refused_at",
            params![
                space_id,
                extension_id,
                sender.as_str(),
                event.to_string(),
                preview,
                now_rfc3339()
            ],
        )?;
        tx.execute(
            "DELETE FROM extension_senders
             WHERE space_id = ?1 AND extension_id = ?2 AND NOT allowed AND sender NOT IN (
                SELECT sender FROM extension_senders
                WHERE space_id = ?1 AND extension_id = ?2 AND NOT allowed
                ORDER BY refused_at DESC, rowid DESC LIMIT ?3)",
            params![space_id, extension_id, MAX_REFUSED_SENDERS],
        )?;
        tx.commit()?;
        self.announce_events(space_id);
        Ok(())
    }

    /// Notes that an event came now. Whoever sent it, the last error stays: it may be the only
    /// trace of a lost message.
    pub fn note_event(&self, space_id: &SpaceId, extension_id: &ExtensionId) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE extension_connections SET last_event_at = ?3
             WHERE space_id = ?1 AND extension_id = ?2",
            params![space_id, extension_id.as_str(), now_rfc3339()],
        )?;
        self.announce_events(space_id);
        Ok(())
    }

    /// Forgets the last error if it still is `old`, because a later event started its first run.
    pub fn clear_event_error(
        &self,
        space_id: &SpaceId,
        extension_id: &ExtensionId,
        old: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let changed = conn.execute(
            "UPDATE extension_connections SET last_error = NULL
             WHERE space_id = ?1 AND extension_id = ?2 AND last_error = ?3",
            params![space_id, extension_id.as_str(), old],
        )?;
        if changed == 1 {
            self.announce_events(space_id);
        }
        Ok(())
    }

    /// Notes why an event failed: `receive`, a run that it started, or the limit per hour. A step's
    /// error can hold a stranger's text, so it is kept as one line of bounded length.
    pub fn note_event_error(
        &self,
        space_id: &SpaceId,
        extension_id: &ExtensionId,
        error: &str,
    ) -> Result<()> {
        let error = bounded(error);
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let changed = conn.execute(
            "UPDATE extension_connections SET last_error = ?3
             WHERE space_id = ?1 AND extension_id = ?2 AND last_error IS NOT ?3",
            params![space_id, extension_id.as_str(), error],
        )?;
        if changed == 1 {
            self.announce_events(space_id);
        }
        Ok(())
    }

    /// Notes why Polvo cannot go on with an event now, though it will try again, or with `None` that
    /// it went on.
    pub fn note_waiting(&self, id: ReceivedEventId, error: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let changed: Option<SpaceId> = conn
            .query_row(
                "UPDATE received_events SET waiting_error = ?2
                 WHERE id = ?1 AND waiting_error IS NOT ?2 RETURNING space_id",
                params![id.0, error.map(bounded)],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(space_id) = changed {
            self.announce_events(&space_id);
        }
        Ok(())
    }

    /// Tells the open pages that the status or the refused senders of an extension changed, or a schedule.
    pub(super) fn announce_events(&self, space_id: &SpaceId) {
        let event = EventEnvelope::change(space_id, "extensions.changed");
        self.event_streams.publish(event);
    }

    /// Notes that the events of an extension are paused until then.
    pub fn pause_events(
        &self,
        space_id: &SpaceId,
        extension_id: &ExtensionId,
        until: DateTime<Utc>,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        // Written as `now_rfc3339` writes it, so that the two compare as text.
        let until = until.to_rfc3339_opts(SecondsFormat::Millis, true);
        conn.execute(
            "UPDATE extension_connections SET paused_until = ?3
             WHERE space_id = ?1 AND extension_id = ?2",
            params![space_id, extension_id.as_str(), until],
        )?;
        self.announce_events(space_id);
        Ok(())
    }
}

fn bounded(error: &str) -> String {
    one_line(error).chars().take(MAX_ERROR_CHARS).collect()
}

/// A name that was one when it was saved.
fn parsed<T: FromStr<Err = String>>(row: &Row<'_>, index: usize) -> rusqlite::Result<T> {
    let text: String = row.get(index)?;
    text.parse().map_err(|err: String| {
        rusqlite::Error::FromSqlConversionFailure(index, Type::Text, err.into())
    })
}
