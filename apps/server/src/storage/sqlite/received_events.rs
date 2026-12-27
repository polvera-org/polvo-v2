//! The webhook requests that were saved, and what became of them.

use anyhow::Result;
use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{OptionalExtension, params};

use super::{Storage, now_rfc3339};
use crate::storage::{AcceptedEvent, SavedRequest};
use crate::types::{
    EventName, ExtensionId, POLVO_EXTENSION, ReceivedEventId, ReceivedEventState, SpaceId,
    WorkflowName,
};

impl Storage {
    /// Saves a webhook request whose signature was checked, for `receive` to read later.
    /// False when the same request was saved before: `delivery_key` is its signature.
    pub fn save_received_event(
        &self,
        space_id: &SpaceId,
        extension_id: &ExtensionId,
        delivery_key: &str,
        headers_json: &str,
        body: &str,
    ) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let added = conn.execute(
            "INSERT INTO received_events
                (space_id, extension_id, delivery_key, headers_json, body, received_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(space_id, extension_id, delivery_key) DO NOTHING",
            params![
                space_id,
                extension_id.as_str(),
                delivery_key,
                headers_json,
                body,
                now_rfc3339()
            ],
        )?;
        Ok(added == 1)
    }

    /// The oldest request after `last` that `receive` has not read yet.
    pub fn next_unread_request(&self, last: ReceivedEventId) -> Result<Option<SavedRequest>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let request = conn
            .query_row(
                "SELECT id, space_id, extension_id, headers_json, body FROM received_events
                 WHERE state = 'received' AND id > ?1 ORDER BY id LIMIT 1",
                [last.0],
                |row| {
                    Ok(SavedRequest {
                        id: ReceivedEventId(row.get(0)?),
                        space_id: row.get(1)?,
                        extension_id: row.get(2)?,
                        headers_json: row.get(3)?,
                        body: row.get(4)?,
                    })
                },
            )
            .optional()?;
        Ok(request)
    }

    /// Notes the service's id of the event in a request. False when another request brought the
    /// same event before.
    pub fn claim_event(&self, id: ReceivedEventId, event_id: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let claimed = conn.execute(
            "UPDATE OR IGNORE received_events SET event_id = ?2 WHERE id = ?1",
            params![id.0, event_id],
        )?;
        Ok(claimed == 1)
    }

    /// The event may start work: its workflows have to run.
    pub fn accept_event(&self, id: ReceivedEventId, event_json: &str) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE received_events SET state = ?2, event_json = ?3, headers_json = '{}', body = ''
             WHERE id = ?1",
            params![id.0, ReceivedEventState::Accepted, event_json],
        )?;
        Ok(())
    }

    /// Saves events that no request brought and that may start work, all or none. Each has its id
    /// and its JSON. Returns how many are new: none when the space is gone, and not one whose id
    /// was saved before.
    pub fn save_accepted_events(
        &self,
        space_id: &SpaceId,
        extension_id: &ExtensionId,
        events: &[(String, String)],
    ) -> Result<usize> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let mut insert = tx.prepare(
            "INSERT INTO received_events
                (space_id, extension_id, delivery_key, event_id, headers_json, body, received_at,
                 state, event_json)
             SELECT space_id, extension_id, ?3, ?3, '{}', '', ?4, ?5, ?6
             FROM extension_connections WHERE space_id = ?1 AND extension_id = ?2
             ON CONFLICT DO NOTHING",
        )?;
        let mut added = 0;
        for (event_id, event_json) in events {
            added += insert.execute(params![
                space_id,
                extension_id,
                event_id,
                now_rfc3339(),
                ReceivedEventState::Accepted,
                event_json
            ])?;
        }
        drop(insert);
        tx.commit()?;
        Ok(added)
    }

    /// Nothing is left to do for an event. What it said is not kept here: only the name of one of
    /// Polvo's own, which the limit per hour counts by.
    pub fn finish_event(&self, id: ReceivedEventId) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE received_events
             SET state = ?2, headers_json = '{}', body = '', event_json =
                 CASE WHEN extension_id = ?3
                 THEN json_object('event', json_extract(event_json, '$.event')) END
             WHERE id = ?1",
            params![id.0, ReceivedEventState::Done, POLVO_EXTENSION],
        )?;
        Ok(())
    }

    /// The oldest accepted event of each conversation: the others wait behind it.
    pub fn first_events_of_conversations(&self) -> Result<Vec<AcceptedEvent>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, space_id, event_json FROM received_events WHERE id IN (
                SELECT MIN(id) FROM received_events WHERE state = 'accepted'
                GROUP BY space_id, extension_id, json_extract(event_json, '$.conversation'))
             ORDER BY id",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(AcceptedEvent {
                id: ReceivedEventId(row.get(0)?),
                space_id: row.get(1)?,
                event_json: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Whether a conversation has an accepted event that has started no workflow yet.
    pub fn has_event_not_started(
        &self,
        space_id: &SpaceId,
        extension_id: &ExtensionId,
        conversation: &str,
    ) -> Result<bool> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let has = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM received_events
                WHERE state = 'accepted' AND space_id = ?1 AND extension_id = ?2
                  AND json_extract(event_json, '$.conversation') = ?3
                  AND id NOT IN (SELECT received_event FROM event_runs))",
            params![space_id, extension_id, conversation],
            |row| row.get(0),
        )?;
        Ok(has)
    }

    /// Whether the oldest accepted event with this name has not started this workflow yet.
    pub fn has_event_for(
        &self,
        space_id: &SpaceId,
        event: &EventName,
        workflow: &WorkflowName,
    ) -> Result<bool> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let has = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM received_events
                WHERE id = (SELECT MIN(id) FROM received_events
                            WHERE state = 'accepted' AND space_id = ?1 AND extension_id = ?2
                              AND json_extract(event_json, '$.event') = ?3)
                  AND id NOT IN (SELECT received_event FROM event_runs WHERE workflow = ?4))",
            params![
                space_id,
                event.extension,
                event.to_string(),
                workflow.as_str()
            ],
            |row| row.get(0),
        )?;
        Ok(has)
    }

    /// The names of the workflows that were started for an event.
    pub fn workflows_started_for(&self, id: ReceivedEventId) -> Result<Vec<String>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare("SELECT workflow FROM event_runs WHERE received_event = ?1")?;
        let rows = stmt.query_map([id.0], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn note_event_run(&self, id: ReceivedEventId, workflow: &WorkflowName) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        // Nothing when the connection was removed meanwhile, and the event with it.
        conn.execute(
            "INSERT INTO event_runs (received_event, workflow, started_at)
             SELECT id, ?2, ?3 FROM received_events WHERE id = ?1",
            params![id.0, workflow.as_str(), now_rfc3339()],
        )?;
        Ok(())
    }

    /// When the `count`th last run that events of an extension started was started, if there were
    /// so many after `since`. With `event`, only the runs of the events with that name.
    pub fn start_of_event_run(
        &self,
        space_id: &SpaceId,
        extension_id: &ExtensionId,
        event: Option<&EventName>,
        count: usize,
        since: DateTime<Utc>,
    ) -> Result<Option<DateTime<Utc>>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let started: Option<String> = conn
            .query_row(
                "SELECT r.started_at FROM event_runs r
                 JOIN received_events e ON e.id = r.received_event
                 WHERE e.space_id = ?1 AND e.extension_id = ?2 AND r.started_at > ?3
                   AND (?5 IS NULL OR json_extract(e.event_json, '$.event') = ?5)
                 ORDER BY r.started_at DESC LIMIT 1 OFFSET ?4",
                params![
                    space_id,
                    extension_id,
                    as_text(since),
                    count.saturating_sub(1),
                    event.map(EventName::to_string)
                ],
                |row| row.get(0),
            )
            .optional()?;
        let started = started.map(|at| DateTime::parse_from_rfc3339(&at));
        Ok(started.transpose()?.map(|at| at.to_utc()))
    }

    /// Deletes the events that are done, came before then and started no run since: an event may
    /// have waited long, and the limit per hour counts its runs from their start.
    pub fn delete_done_events(&self, before: DateTime<Utc>) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "DELETE FROM received_events WHERE state = ?1 AND received_at < ?2
               AND NOT EXISTS (SELECT 1 FROM event_runs
                               WHERE received_event = received_events.id AND started_at >= ?2)",
            params![ReceivedEventState::Done, as_text(before)],
        )?;
        Ok(())
    }
}

/// As `now_rfc3339` writes it, so that the two compare as text.
pub(super) fn as_text(time: DateTime<Utc>) -> String {
    time.to_rfc3339_opts(SecondsFormat::Millis, true)
}
