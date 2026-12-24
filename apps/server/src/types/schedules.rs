//! When the owner wants something to start: days of the week, one time and one zone.

use chrono::{DateTime, NaiveTime, TimeDelta, TimeZone, Utc, Weekday, WeekdaySet};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

use crate::types::EventName;

/// A schedule of a space. The database counts them, and gives no number twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ScheduleId(pub i64);

impl ScheduleId {
    /// The event that a schedule raises. It is one of Polvo's own extension, so the owner turns
    /// workflows on for it as for any other event.
    pub fn event(self) -> EventName {
        let name = format!("polvo.schedule-{}", self.0);
        name.parse().expect("the name of a schedule's event")
    }
}

/// Some days of the week, at one time of the day in one zone. It has at least one day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(into = "ScheduleTimeText")]
pub struct ScheduleTime {
    days: WeekdaySet,
    at: NaiveTime,
    zone: Tz,
}

/// A [`ScheduleTime`] as the page and the database write it. Nothing in it is checked.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduleTimeText {
    /// `mon` to `sun`.
    pub days: Vec<String>,
    /// `HH:MM`.
    pub at: String,
    /// A name of the IANA database, such as `Europe/Lisbon`.
    pub zone: String,
}

impl ScheduleTime {
    /// The first time after `now`.
    ///
    /// When the clocks go forward over the time, it is the first minute after the gap. When they
    /// go back and the time comes twice, it is the first of the two and never the second.
    pub fn next_after(&self, now: DateTime<Utc>) -> DateTime<Utc> {
        let today = now.with_timezone(&self.zone).date_naive();
        today
            .iter_days()
            .filter(|day| self.days.contains(chrono::Datelike::weekday(day)))
            .map(|day| self.first_minute_from(day.and_time(self.at)))
            .find(|time| *time > now)
            .expect("a schedule has a day in every week")
    }

    /// The local time `time`, or the first minute after it that exists.
    fn first_minute_from(&self, time: chrono::NaiveDateTime) -> DateTime<Utc> {
        (0..)
            .map(|minutes| time + TimeDelta::minutes(minutes))
            .find_map(|time| self.zone.from_local_datetime(&time).earliest())
            .expect("a gap in the local time ends")
            .to_utc()
    }
}

impl TryFrom<ScheduleTimeText> for ScheduleTime {
    type Error = String;

    fn try_from(text: ScheduleTimeText) -> Result<Self, String> {
        let days = text.days.iter().map(|day| {
            day.parse::<Weekday>()
                .map_err(|_| format!("`{day}` is not a day: use mon, tue, wed, thu, fri, sat, sun"))
        });
        let days: WeekdaySet = days.collect::<Result<_, _>>()?;
        if days.is_empty() {
            return Err("Pick at least one day".to_string());
        }
        let at = NaiveTime::parse_from_str(&text.at, "%H:%M")
            .map_err(|_| format!("`{}` is not a time: write it as 08:00", text.at))?;
        let zone = text
            .zone
            .parse()
            .map_err(|_| format!("`{}` is not a time zone such as Europe/Lisbon", text.zone))?;
        Ok(Self { days, at, zone })
    }
}

impl From<ScheduleTime> for ScheduleTimeText {
    fn from(time: ScheduleTime) -> Self {
        let days = time.days.iter(Weekday::Mon);
        Self {
            days: days.map(|day| day.to_string().to_lowercase()).collect(),
            at: time.at.format("%H:%M").to_string(),
            zone: time.zone.name().to_string(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Schedule {
    pub id: ScheduleId,
    /// What the owner turns a workflow on for.
    pub event: EventName,
    #[serde(flatten)]
    pub time: ScheduleTime,
    pub next_at: DateTime<Utc>,
}

/// Answer of `GET …/schedules`, and of every change under it.
#[derive(Debug, Serialize)]
pub struct SchedulesResponse {
    pub v: u32,
    /// The oldest first, so the last one is the one just added.
    pub schedules: Vec<Schedule>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAILY: &[&str] = &["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

    fn time(days: &[&str], at: &str, zone: &str) -> Result<ScheduleTime, String> {
        ScheduleTimeText {
            days: days.iter().map(|day| day.to_string()).collect(),
            at: at.to_string(),
            zone: zone.to_string(),
        }
        .try_into()
    }

    /// Asserts the times that follow `now`, each asked for at the one before.
    #[track_caller]
    fn follow(days: &[&str], at: &str, zone: &str, now: &str, expected: &[&str]) {
        let time = time(days, at, zone).unwrap();
        let mut now: DateTime<Utc> = now.parse().unwrap();
        for expected in expected {
            now = time.next_after(now);
            assert_eq!(now, expected.parse::<DateTime<Utc>>().unwrap());
        }
    }

    #[test]
    fn the_next_time_is_after_now_and_never_now() {
        follow(
            DAILY,
            "08:00",
            "UTC",
            "2027-01-04T07:59:59.999Z",
            &["2027-01-04T08:00:00Z"],
        );
        follow(
            DAILY,
            "08:00",
            "UTC",
            "2027-01-04T08:00:00Z",
            &["2027-01-05T08:00:00Z"],
        );
        follow(
            DAILY,
            "23:59",
            "UTC",
            "2027-01-04T23:59:00Z",
            &["2027-01-05T23:59:00Z"],
        );
    }

    #[test]
    fn a_week_ends_and_the_next_one_begins() {
        let weekdays = &["fri", "mon", "tue", "wed", "thu"];
        // From a Thursday, over the weekend and over the end of a year.
        follow(
            weekdays,
            "08:00",
            "UTC",
            "2026-12-31T07:00:00Z",
            &[
                "2026-12-31T08:00:00Z",
                "2027-01-01T08:00:00Z",
                "2027-01-04T08:00:00Z",
            ],
        );
        // One day a week, asked on that day after its time.
        follow(
            &["sun"],
            "08:00",
            "UTC",
            "2027-01-03T08:00:00Z",
            &["2027-01-10T08:00:00Z"],
        );
    }

    #[test]
    fn the_day_is_the_one_of_the_zone() {
        // Monday 08:00 in Tokyo is still Sunday in UTC, and Sunday 20:00 in Los Angeles is Monday.
        follow(
            &["mon"],
            "08:00",
            "Asia/Tokyo",
            "2027-01-03T12:00:00Z",
            &["2027-01-03T23:00:00Z"],
        );
        follow(
            &["sun"],
            "20:00",
            "America/Los_Angeles",
            "2027-01-04T03:00:00Z",
            &["2027-01-04T04:00:00Z", "2027-01-11T04:00:00Z"],
        );
    }

    #[test]
    fn the_local_time_stays_when_the_clocks_change() {
        follow(
            DAILY,
            "08:00",
            "Europe/Lisbon",
            "2027-03-27T00:00:00Z",
            &[
                "2027-03-27T08:00:00Z",
                "2027-03-28T07:00:00Z",
                "2027-03-29T07:00:00Z",
            ],
        );
        follow(
            DAILY,
            "08:00",
            "Europe/Lisbon",
            "2027-10-30T00:00:00Z",
            &[
                "2027-10-30T07:00:00Z",
                "2027-10-31T08:00:00Z",
                "2027-11-01T08:00:00Z",
            ],
        );
    }

    #[test]
    fn a_time_that_the_clocks_skip_comes_once_when_the_gap_ends() {
        // In Berlin 02:00 is followed by 03:00 on 2027-03-28.
        follow(
            DAILY,
            "02:30",
            "Europe/Berlin",
            "2027-03-27T12:00:00Z",
            &["2027-03-28T01:00:00Z", "2027-03-29T00:30:00Z"],
        );
        // In Nuuk the last hour of Saturday 2027-03-27 is skipped: the gap ends on Sunday.
        follow(
            &["sat"],
            "23:30",
            "America/Nuuk",
            "2027-03-27T12:00:00Z",
            &["2027-03-28T01:00:00Z", "2027-04-04T00:30:00Z"],
        );
    }

    #[test]
    fn a_time_that_comes_twice_counts_once() {
        // In Berlin the hour from 02:00 comes twice on 2027-10-31.
        let next = "2027-11-01T01:30:00Z";
        follow(
            DAILY,
            "02:30",
            "Europe/Berlin",
            "2027-10-30T12:00:00Z",
            &["2027-10-31T00:30:00Z", next],
        );
        // Asked between the two, and in the second hour before its 02:30.
        follow(
            DAILY,
            "02:30",
            "Europe/Berlin",
            "2027-10-31T00:45:00Z",
            &[next],
        );
        follow(
            DAILY,
            "02:30",
            "Europe/Berlin",
            "2027-10-31T01:10:00Z",
            &[next],
        );
    }

    #[test]
    fn a_zone_without_daylight_saving_keeps_its_hour_in_utc() {
        for (now, next) in [
            (
                "2027-03-27T22:00:00Z",
                ["2027-03-28T21:00:00Z", "2027-03-29T21:00:00Z"],
            ),
            (
                "2027-10-30T22:00:00Z",
                ["2027-10-31T21:00:00Z", "2027-11-01T21:00:00Z"],
            ),
        ] {
            follow(DAILY, "02:30", "Asia/Kolkata", now, &next);
        }
    }

    #[test]
    fn a_wrong_part_is_refused_with_what_is_wrong() {
        for (days, at, zone, part) in [
            (&[][..], "08:00", "UTC", "at least one day"),
            (&["someday"], "08:00", "UTC", "`someday`"),
            (&["mon"], "24:00", "UTC", "`24:00`"),
            (&["mon"], "08:00:30", "UTC", "`08:00:30`"),
            (&["mon"], "", "UTC", "``"),
            (&["mon"], "08:00", "Europe/Atlantis", "`Europe/Atlantis`"),
            (&["mon"], "08:00", "", "``"),
        ] {
            let why = time(days, at, zone).unwrap_err();
            assert!(why.contains(part), "{why}");
        }
    }

    #[test]
    fn it_is_written_in_the_order_of_the_week_and_each_day_once() {
        let text: ScheduleTimeText = time(&["sun", "Mon", "sun"], "8:05", "Asia/Calcutta")
            .unwrap()
            .into();
        assert_eq!(text.days, ["mon", "sun"]);
        // An older name of a zone stays as the browser gave it.
        assert_eq!(
            (text.at.as_str(), text.zone.as_str()),
            ("08:05", "Asia/Calcutta")
        );
    }
}
