//! The schedules of a space: when each one is due. What it starts is in `event_subscriptions`.

use anyhow::Result;
use chrono::{DateTime, Utc};
use rusqlite::{OptionalExtension, params};

use super::received_events::as_text;
use super::{Storage, now_rfc3339};
use crate::types::{Schedule, ScheduleId, ScheduleTime, ScheduleTimeText, SpaceId};

impl Storage {
    /// The schedules of a space, the oldest first.
    pub fn schedules(&self, space_id: &SpaceId) -> Result<Vec<Schedule>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, days, at, zone, next_at FROM schedules WHERE space_id = ?1 ORDER BY id",
        )?;
        let mut rows = stmt.query([space_id])?;
        let mut schedules = Vec::new();
        while let Some(row) = rows.next()? {
            let id = ScheduleId(row.get(0)?);
            let days: String = row.get(1)?;
            let time = ScheduleTimeText {
                days: serde_json::from_str(&days)?,
                at: row.get(2)?,
                zone: row.get(3)?,
            };
            let next_at: String = row.get(4)?;
            schedules.push(Schedule {
                id,
                event: id.event(),
                problem: ScheduleTime::try_from(time.clone()).err(),
                time,
                next_at: next_at.parse()?,
            });
        }
        Ok(schedules)
    }

    pub fn add_schedule(
        &self,
        space_id: &SpaceId,
        time: ScheduleTime,
        next_at: DateTime<Utc>,
    ) -> Result<()> {
        let text = ScheduleTimeText::from(time);
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "INSERT INTO schedules (space_id, days, at, zone, next_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                space_id,
                serde_json::to_string(&text.days)?,
                text.at,
                text.zone,
                as_text(next_at),
                now_rfc3339()
            ],
        )?;
        self.announce_events(space_id);
        Ok(())
    }

    /// False when the space has no such schedule.
    ///
    /// The same time again keeps `next_at`: it can be due and not started yet.
    pub fn change_schedule(
        &self,
        space_id: &SpaceId,
        id: ScheduleId,
        time: ScheduleTime,
        next_at: DateTime<Utc>,
    ) -> Result<bool> {
        let text = ScheduleTimeText::from(time);
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let changed = conn.execute(
            "UPDATE schedules SET days = ?3, at = ?4, zone = ?5, next_at =
                 CASE WHEN days = ?3 AND at = ?4 AND zone = ?5 THEN next_at ELSE ?6 END
             WHERE space_id = ?1 AND id = ?2",
            params![
                space_id,
                id.0,
                serde_json::to_string(&text.days)?,
                text.at,
                text.zone,
                as_text(next_at)
            ],
        )?;
        if changed == 1 {
            self.announce_events(space_id);
        }
        Ok(changed == 1)
    }

    /// Sets the next time, unless the owner changed or removed the schedule since `from` was read.
    pub fn move_schedule(
        &self,
        id: ScheduleId,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let space_id: Option<SpaceId> = conn
            .query_row(
                "UPDATE schedules SET next_at = ?3 WHERE id = ?1 AND next_at = ?2
                 RETURNING space_id",
                params![id.0, as_text(from), as_text(to)],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(space_id) = space_id {
            self.announce_events(&space_id);
        }
        Ok(())
    }

    /// Removes a schedule, and turns off the workflows that were on for its event. False when the
    /// space has no such schedule.
    pub fn delete_schedule(&self, space_id: &SpaceId, id: ScheduleId) -> Result<bool> {
        let event = id.event();
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let deleted = tx.execute(
            "DELETE FROM schedules WHERE space_id = ?1 AND id = ?2",
            params![space_id, id.0],
        )?;
        tx.execute(
            "DELETE FROM event_subscriptions
             WHERE space_id = ?1 AND extension_id = ?2 AND event = ?3",
            params![space_id, event.extension, event.to_string()],
        )?;
        tx.commit()?;
        if deleted == 1 {
            self.announce_events(space_id);
        }
        Ok(deleted == 1)
    }
}
