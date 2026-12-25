//! The clock: a schedule that is due raises its event.

use std::time::Duration;

use anyhow::Result;
use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use serde_json::Value;
use tracing::error;

use super::raise_event;
use crate::extensions::ReceivedEvent;
use crate::turns::Turns;
use crate::types::{Schedule, ScheduleTime, SpaceId};

const LOOK_EVERY: Duration = Duration::from_secs(30);

/// Raises the events of the schedules for as long as the server runs.
pub async fn run_schedules(turns: Turns) {
    loop {
        if let Err(err) = raise_due_schedules(&turns, Utc::now()) {
            error!(error = %format!("{err:#}"), "failed to look for schedules that are due");
        }
        tokio::time::sleep(LOOK_EVERY).await;
    }
}

/// Raises the event of every schedule that is due at `now`, and sets its next time. A schedule that
/// fails is tried again at the next look, and holds back no other one.
pub fn raise_due_schedules(turns: &Turns, now: DateTime<Utc>) -> Result<()> {
    for space in turns.storage.list_spaces()? {
        let schedules = match turns.storage.schedules(&space.id) {
            Ok(schedules) => schedules,
            Err(err) => {
                error!(space = %space.id, error = %format!("{err:#}"), "failed to read the schedules of a space");
                continue;
            }
        };
        for schedule in schedules {
            if let Err(err) = look_at(turns, &space.id, &schedule, now) {
                error!(event = %schedule.event, error = %format!("{err:#}"), "failed to raise the event of a schedule");
            }
        }
    }
    Ok(())
}

/// The event comes before the next time: after a stop in between, the same event is raised again
/// and dropped as a repeat. However many times passed while Polvo was down, it is one event.
fn look_at(
    turns: &Turns,
    space_id: &SpaceId,
    schedule: &Schedule,
    now: DateTime<Utc>,
) -> Result<()> {
    // The page says what is wrong with it.
    let Ok(time) = ScheduleTime::try_from(schedule.time.clone()) else {
        return Ok(());
    };
    // The rules of its zone may have changed since `next_at` was saved: this is the same time by
    // the rules of now, up to half a day earlier or later.
    let due = time.next_after(schedule.next_at - TimeDelta::hours(12));
    if due <= now {
        let event = event_at(schedule, &time, due);
        // One waits at most, or a workflow that was held for a week would then run seven times.
        let waits = turns.storage.has_event_not_started(
            space_id,
            &event.event.extension,
            &event.conversation,
        )?;
        if !waits {
            raise_event(turns, space_id, &event)?;
        }
    }
    // Not today's time again when new rules move it to later than the run of today. One further
    // ahead than the time after the next was saved while the clock was wrong.
    let next = if due <= now || due > time.next_after(time.next_after(now)) {
        time.next_after(now)
    } else {
        due
    };
    if next != schedule.next_at {
        let storage = &turns.storage;
        storage.move_schedule(schedule.id, schedule.next_at, next)?;
    }
    Ok(())
}

fn event_at(schedule: &Schedule, time: &ScheduleTime, due: DateTime<Utc>) -> ReceivedEvent {
    let id = schedule.id.0;
    ReceivedEvent {
        event: schedule.event.clone(),
        id: format!("{id}@{}", due.to_rfc3339_opts(SecondsFormat::Secs, true)),
        conversation: format!("schedule-{id}"),
        from: "schedule".to_string(),
        text: format!("Scheduled for {}", time.in_words(due)),
        data: Value::Null,
        restricted: false,
    }
}
