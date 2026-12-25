//! When the owner wants something to start: days of the week, one time and one zone.

use chrono::{DateTime, Datelike, NaiveDateTime, NaiveTime, TimeDelta, Timelike, Utc};
use chrono::{Weekday, WeekdaySet};
use jiff::tz::{AmbiguousOffset, Offset, TimeZone, TimeZoneDatabase};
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
#[derive(Debug, Clone)]
pub struct ScheduleTime {
    days: WeekdaySet,
    at: NaiveTime,
    /// As the browser gave it, which can be an older name of the zone.
    zone_name: String,
    zone: TimeZone,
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
        let second = jiff::Timestamp::from_second(now.timestamp()).expect("a time of this age");
        let today = now.naive_utc() + seconds(self.zone.to_offset(second));
        today
            .date()
            .iter_days()
            .filter(|day| self.days.contains(day.weekday()))
            .map(|day| self.first_minute_from(day.and_time(self.at)))
            .find(|time| *time > now)
            .expect("a schedule has a day in every week")
    }

    /// `Monday 4 January 2027 at 08:00, Europe/Lisbon`: a moment on the clocks of its zone.
    pub fn in_words(&self, at: DateTime<Utc>) -> String {
        let second = jiff::Timestamp::from_second(at.timestamp()).expect("a time of this age");
        let there = at.naive_utc() + seconds(self.zone.to_offset(second));
        format!(
            "{}, {}",
            there.format("%A %-d %B %Y at %H:%M"),
            self.zone_name
        )
    }

    /// The local time `time`, or the first minute after it that exists.
    fn first_minute_from(&self, time: NaiveDateTime) -> DateTime<Utc> {
        (0..)
            .map(|minutes| time + TimeDelta::minutes(minutes))
            .find_map(|time| self.first_with_local_time(time))
            .expect("a gap in the local time ends")
    }

    /// None when the clocks skip `time`, and the first of the two when it comes twice.
    fn first_with_local_time(&self, time: NaiveDateTime) -> Option<DateTime<Utc>> {
        let civil = jiff::civil::DateTime::new(
            time.year() as i16,
            time.month() as i8,
            time.day() as i8,
            time.hour() as i8,
            time.minute() as i8,
            0,
            0,
        )
        .expect("a date of this age");
        let offset = match self.zone.to_ambiguous_timestamp(civil).offset() {
            AmbiguousOffset::Unambiguous { offset } => offset,
            AmbiguousOffset::Fold { before, .. } => before,
            AmbiguousOffset::Gap { .. } => return None,
        };
        Some((time - seconds(offset)).and_utc())
    }
}

fn seconds(offset: Offset) -> TimeDelta {
    TimeDelta::seconds(offset.seconds().into())
}

/// The name of a zone as the IANA database writes it, and its rules.
///
/// The rules are the ones of the system, which its updates keep current. Only a system without any
/// zone data gets the copy in the binary. That copy also has every name: the zone folder has files
/// that are no zone, such as `localtime`, and Debian leaves out older names that browsers still
/// give, such as `Asia/Calcutta`. For those it knows the name of today.
fn find_zone(name: &str, system: &TimeZoneDatabase) -> Option<(String, TimeZone)> {
    let named = TimeZoneDatabase::bundled().get(name).ok()?;
    let name = named.iana_name()?;
    let name_of_today = match name {
        // jiff keeps these as they are. In the IANA database they are links to a place.
        "EST5EDT" => "America/New_York",
        "CST6CDT" => "America/Chicago",
        "MST7MDT" => "America/Denver",
        "PST8PDT" => "America/Los_Angeles",
        _ => named.primary_iana_name().unwrap_or(name),
    };
    let rules = system.get(name).or_else(|_| system.get(name_of_today));
    Some((name.to_string(), rules.ok()?))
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
        let zone = &text.zone;
        if zone.starts_with(['+', '-']) {
            return Err(format!(
                "`{zone}` is an offset, which does not follow daylight saving time: choose the name of a place, such as Europe/Lisbon"
            ));
        }
        let (zone_name, zone) = find_zone(zone, jiff::tz::db()).ok_or_else(|| {
            format!("This computer knows no time zone `{zone}`: use one such as Europe/Lisbon")
        })?;
        Ok(Self {
            days,
            at,
            zone_name,
            zone,
        })
    }
}

impl From<ScheduleTime> for ScheduleTimeText {
    fn from(time: ScheduleTime) -> Self {
        let days = time.days.iter(Weekday::Mon);
        Self {
            days: days.map(|day| day.to_string().to_lowercase()).collect(),
            at: time.at.format("%H:%M").to_string(),
            zone: time.zone_name,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Schedule {
    pub id: ScheduleId,
    /// What the owner turns a workflow on for.
    pub event: EventName,
    #[serde(flatten)]
    pub time: ScheduleTimeText,
    pub next_at: DateTime<Utc>,
    /// Why it cannot start, such as a zone that this computer does not know. `next_at` then means
    /// nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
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

    /// Asserts the times that follow `now`, each asked for at the one before. The zone rules are
    /// the copy in the binary, so the result does not depend on the zone data of this computer.
    #[track_caller]
    fn follow(days: &[&str], at: &str, zone: &str, now: &str, expected: &[&str]) {
        let mut time = time(days, at, zone).unwrap();
        time.zone = TimeZoneDatabase::bundled().get(zone).unwrap();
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
    fn the_copy_in_the_binary_has_the_rules_of_2026() {
        for (zone, next) in [
            ("America/Vancouver", "2027-01-15T15:00:00Z"),
            ("America/Edmonton", "2027-01-15T14:00:00Z"),
            ("America/Winnipeg", "2027-01-15T13:00:00Z"),
            ("America/Havana", "2027-01-15T12:00:00Z"),
            ("Africa/Casablanca", "2027-01-15T08:00:00Z"),
        ] {
            follow(DAILY, "08:00", zone, "2027-01-15T00:00:00Z", &[next]);
        }
    }

    /// In a zone folder where every file has the rules of Tokyo, which no zone here has in truth.
    #[test]
    fn the_rules_of_the_system_win_also_for_an_older_name() {
        let folder = tempfile::tempdir().unwrap();
        for (name, file) in [
            ("America/Vancouver", "America/Vancouver"),
            ("Asia/Calcutta", "Asia/Kolkata"),
            ("EST5EDT", "America/New_York"),
            ("CST6CDT", "America/Chicago"),
            ("MST7MDT", "America/Denver"),
            ("PST8PDT", "America/Los_Angeles"),
        ] {
            let file = folder.path().join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::copy("/usr/share/zoneinfo/Asia/Tokyo", file).unwrap();
            let system = TimeZoneDatabase::from_dir(folder.path()).unwrap();
            let (found, rules) = find_zone(name, &system).unwrap();
            assert_eq!(found, name);
            let offset = rules.to_offset(jiff::Timestamp::UNIX_EPOCH);
            assert_eq!(offset, jiff::tz::offset(9), "{name}");
        }
    }

    #[test]
    fn a_moment_is_said_on_the_clocks_of_the_zone() {
        let tokyo = time(DAILY, "08:00", "Asia/Tokyo").unwrap();
        let sunday_in_utc = "2027-01-03T23:00:00Z".parse().unwrap();
        assert_eq!(
            tokyo.in_words(sunday_in_utc),
            "Monday 4 January 2027 at 08:00, Asia/Tokyo"
        );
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
            // Files of the zone folder, and a name that jiff takes for UTC.
            (&["mon"], "08:00", "localtime", "`localtime`"),
            (&["mon"], "08:00", "posixrules", "`posixrules`"),
            (&["mon"], "08:00", "../../etc/localtime", "`../../etc"),
            (&["mon"], "08:00", "Etc/Unknown", "`Etc/Unknown`"),
            // An offset has no rule for daylight saving time, so the schedule would drift by an
            // hour when the clocks change.
            (&["mon"], "08:00", "+05:30", "choose the name of a place"),
            (&["mon"], "08:00", "-08:00", "choose the name of a place"),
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
        // An older name of a zone stays as the browser gave it, on Debian too, which has no file
        // for it.
        assert_eq!(
            (text.at.as_str(), text.zone.as_str()),
            ("08:05", "Asia/Calcutta")
        );
    }
}
