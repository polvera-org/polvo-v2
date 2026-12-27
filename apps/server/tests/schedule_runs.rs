//! The clock: a schedule that is due starts what the owner turned on for it. The tests say what
//! time it is, so none waits for a real one.

mod support;

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, SecondsFormat, Utc};
use http::StatusCode;
use polvo::extensions::{ReceivedEvent, write_built_in};
use polvo::runtime::ScriptedRuntime;
use polvo::storage::Storage;
use polvo::turns::Turns;
use polvo::types::ThreadId;
use polvo::workflows::{
    self, MAX_EVENT_RUNS_PER_HOUR, TURN_HOOKS, dispatch_events, raise_due_schedules, raise_event,
};
use rusqlite::Connection;
use sandcrab_workflow::{Engine, RunFilter, RunRecord, RunState};
use serde_json::{Value, json};
use support::{Fixture, wait_until};

const SOON: Duration = Duration::from_secs(60);
const REPORT: &str = "steps: [{ id: report, type: agent_turn, with: { chat: origin } }]";
/// 08:00 in Lisbon, which has the time of UTC in winter. The first is a Monday.
const MONDAY: &str = "2027-01-04T08:00:00Z";
const TUESDAY: &str = "2027-01-05T08:00:00Z";
const WEDNESDAY: &str = "2027-01-06T08:00:00Z";

struct Clock {
    fx: Fixture,
}

impl Clock {
    /// A space with schedule 1, every day at 08:00 in Lisbon, first due on `MONDAY`.
    async fn new(delay_ms: u64) -> Self {
        let fx = Fixture::new(delay_ms);
        write_built_in(&fx.services.data_dir).unwrap();
        let clock = Self { fx };
        clock.write(REPORT);
        clock.add("08:00").await;
        clock.set_next(1, MONDAY);
        clock
    }

    async fn ok(&self, method: &str, path: &str, body: Option<Value>) -> Value {
        let uri = format!("/api/v1/spaces/{}{path}", self.fx.space_id);
        let (status, answer) = self.fx.http(method, &uri, body).await;
        assert_eq!(status, StatusCode::OK, "{method} {path}: {answer}");
        answer
    }

    async fn add(&self, at: &str) {
        let days = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
        let time = json!({ "days": days, "at": at, "zone": "Europe/Lisbon" });
        self.ok("POST", "/schedules", Some(time)).await;
    }

    fn write(&self, workflow: &str) {
        self.write_as("report", workflow);
    }

    fn write_as(&self, name: &str, workflow: &str) {
        let dir = self.fx.space_dir.join("workflows");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{name}.yaml")), workflow).unwrap();
    }

    /// The owner reads the workflow and turns it on for a schedule.
    async fn turn_on(&self, id: i64) {
        self.turn_on_as("report", id).await;
    }

    async fn turn_on_as(&self, name: &str, id: i64) {
        let path = format!("/extensions/polvo/events/polvo.schedule-{id}/workflows/{name}");
        let review = format!("{path}?agent_id=polvo");
        let read = self.ok("GET", &review, None).await;
        let body = json!({ "agent_id": "polvo", "sha256": read["sha256"] });
        self.ok("PUT", &path, Some(body)).await;
    }

    async fn status(&self) -> Value {
        self.ok("GET", "/extensions/polvo/events", None).await
    }

    /// Whether an event waits for each workflow that is on, by its name.
    async fn event_waits(&self) -> Vec<bool> {
        let status = self.status().await;
        let on = status["subscriptions"].as_array().unwrap();
        on.iter()
            .map(|on| on["event_waits"].as_bool().unwrap())
            .collect()
    }

    /// The next time of every schedule, as the page gets it.
    async fn next(&self) -> Vec<String> {
        let listed = self.ok("GET", "/schedules", None).await;
        let next = |one: &Value| one["next_at"].as_str().unwrap().to_string();
        let schedules = listed["schedules"].as_array().unwrap();
        schedules.iter().map(next).collect()
    }

    fn db(&self) -> Connection {
        Connection::open(self.fx.services.data_dir.join("polvo.sqlite3")).unwrap()
    }

    fn set_next(&self, id: i64, at: &str) {
        let at = time(at).to_rfc3339_opts(SecondsFormat::Millis, true);
        let sql = "UPDATE schedules SET next_at = ?2 WHERE id = ?1";
        self.db().execute(sql, (id, at)).unwrap();
    }

    /// The clock looks at this time.
    fn look(&self, now: &str) {
        raise_due_schedules(&self.fx.turns, time(now)).unwrap();
    }

    fn dispatch(&self) {
        tokio::spawn(dispatch_events(self.fx.turns.clone()));
    }

    /// The state of every event that was raised, the oldest first.
    fn states(&self) -> Vec<String> {
        let db = self.db();
        let sql = "SELECT state FROM received_events ORDER BY id";
        let mut rows = db.prepare(sql).unwrap();
        let rows = rows.query_map([], |row| row.get(0)).unwrap();
        rows.collect::<Result<_, _>>().unwrap()
    }

    async fn all_done(&self, count: usize) {
        wait_until(SOON, || self.states() == vec!["done"; count]).await;
    }

    fn runs(&self) -> Vec<RunRecord> {
        runs_in(&self.fx.turns.workflows().unwrap())
    }
}

fn time(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

fn runs_in(engine: &Engine) -> Vec<RunRecord> {
    let mut runs = engine.runs(&RunFilter::default()).unwrap();
    runs.reverse();
    runs
}

fn ids(runs: &[RunRecord]) -> Vec<&str> {
    runs.iter()
        .map(|run| run.input["id"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn a_schedule_that_is_due_runs_its_workflow_each_time_in_one_chat() {
    let clock = Clock::new(5).await;
    clock.turn_on(1).await;
    clock.dispatch();
    clock.look("2027-01-04T07:59:59Z");
    assert!(clock.states().is_empty());
    assert_eq!(clock.next().await, [MONDAY]);

    let mut told = clock.fx.storage.event_streams.subscribe(&clock.fx.space_id);
    // Two looks at the same time are one event.
    clock.look(MONDAY);
    clock.look(MONDAY);
    assert_eq!(clock.next().await, [TUESDAY]);
    // An open page is told: for the event, and for the next time.
    let mut changes = 0;
    while let Ok(event) = told.try_recv() {
        changes += usize::from(event.kind == "extensions.changed");
    }
    assert!(changes >= 2, "{changes}");
    clock.all_done(1).await;
    clock.look("2027-01-05T08:00:29Z");
    assert_eq!(clock.next().await, [WEDNESDAY]);
    clock.all_done(2).await;

    let runs = clock.runs();
    assert_eq!(ids(&runs), [format!("1@{MONDAY}"), format!("1@{TUESDAY}")]);
    assert!(runs.iter().all(|run| run.state == RunState::Done));
    assert_eq!(runs[0].origin, runs[1].origin);
    let origin = runs[0].origin.as_ref().unwrap();
    let chat: ThreadId = origin.strip_prefix("event:").unwrap().into();
    assert_ne!(chat, clock.fx.thread_id);
    let sql = "SELECT text FROM messages WHERE thread_id = ?1 AND source_service = 'polvo'
               ORDER BY rowid";
    let db = clock.db();
    let mut said = db.prepare(sql).unwrap();
    let said = said.query_map([&chat], |row| row.get(0)).unwrap();
    let said: Vec<String> = said.collect::<Result<_, _>>().unwrap();
    assert_eq!(
        said,
        [
            "Scheduled for Monday 4 January 2027 at 08:00, Europe/Lisbon",
            "Scheduled for Tuesday 5 January 2027 at 08:00, Europe/Lisbon"
        ]
    );
    let answers: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM runs WHERE thread_id = ?1 AND status = 'succeeded'",
            [&chat],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(answers, 2);
}

#[tokio::test]
async fn a_stop_between_the_event_and_the_next_time_repeats_nothing() {
    let clock = Clock::new(5).await;
    clock.turn_on(1).await;
    clock.dispatch();
    clock.look(MONDAY);
    clock.all_done(1).await;
    clock.set_next(1, MONDAY);
    clock.look(MONDAY);
    assert_eq!(clock.next().await, [TUESDAY]);
    assert_eq!(clock.states(), ["done"]);
    assert_eq!(clock.runs().len(), 1);
}

#[tokio::test]
async fn times_that_passed_while_polvo_was_down_are_one_run() {
    let clock = Clock::new(5).await;
    clock.turn_on(1).await;

    // The same data folder, as `main` opens it on Wednesday, after the third time that passed.
    let data_dir = &clock.fx.services.data_dir;
    let storage = Storage::open(&data_dir.join("polvo.sqlite3")).unwrap();
    storage.mark_interrupted_on_startup().unwrap();
    let runtime = Arc::new(ScriptedRuntime::new(5));
    let turns = Turns::new(storage, runtime, TURN_HOOKS, data_dir.clone());
    let engine = workflows::open(&turns, data_dir).unwrap();
    workflows::resume(&turns).await.unwrap();
    tokio::spawn(dispatch_events(turns.clone()));
    for now in ["2027-01-06T09:00:00Z", "2027-01-06T09:00:30Z"] {
        raise_due_schedules(&turns, time(now)).unwrap();
    }

    clock.all_done(1).await;
    assert_eq!(ids(&runs_in(&engine)), [format!("1@{MONDAY}")]);
    assert_eq!(clock.next().await, ["2027-01-07T08:00:00Z"]);
}

#[tokio::test]
async fn a_changed_file_starts_nothing_and_one_event_waits_for_the_approval() {
    let clock = Clock::new(5).await;
    clock.turn_on(1).await;
    clock.write(&format!("{REPORT}\n"));
    clock.dispatch();
    assert_eq!(clock.event_waits().await, [false]);
    for now in [MONDAY, TUESDAY, WEDNESDAY] {
        clock.look(now);
    }
    // An event of another schedule, with nothing on for it, ends: the worker has looked at both.
    clock.add("09:00").await;
    clock.set_next(2, MONDAY);
    clock.look(WEDNESDAY);
    wait_until(SOON, || clock.states() == ["accepted", "done"]).await;
    assert!(clock.runs().is_empty());
    let status = clock.status().await;
    assert_eq!(status["subscriptions"][0]["state"], "changed");
    assert_eq!(clock.event_waits().await, [true]);

    clock.turn_on(1).await;
    assert_eq!(clock.event_waits().await, [false]);
    clock.all_done(2).await;
    assert_eq!(ids(&clock.runs()), [format!("1@{MONDAY}")]);
}

/// What the page says of two workflows on one schedule when the file of the second changed.
#[tokio::test]
async fn a_changed_second_workflow_holds_the_first_after_one_run_and_one_later_time_is_kept() {
    let clock = Clock::new(5).await;
    clock.write_as("zeta", REPORT);
    clock.turn_on(1).await;
    clock.turn_on_as("zeta", 1).await;
    clock.write_as("zeta", &format!("{REPORT}\n"));
    clock.dispatch();
    clock.look(MONDAY);
    let sql = "SELECT COUNT(*) FROM event_runs";
    let noted = || {
        let count = clock.db().query_row(sql, [], |row| row.get::<_, i64>(0));
        count.unwrap() == 1
    };
    wait_until(SOON, noted).await;
    clock.look(TUESDAY);
    clock.look(WEDNESDAY);
    assert_eq!(clock.states(), ["accepted", "accepted"]);
    // The first one changes too: what waits still waits for the second.
    clock.write(&format!("{REPORT}\n"));
    assert_eq!(clock.event_waits().await, [false, true]);
    clock.write(REPORT);
    assert_eq!(clock.runs().len(), 1);

    clock.turn_on_as("zeta", 1).await;
    clock.all_done(2).await;
    let (monday, tuesday) = (format!("1@{MONDAY}"), format!("1@{TUESDAY}"));
    assert_eq!(
        ids(&clock.runs()),
        [&monday, &monday, &tuesday, &tuesday].map(String::as_str)
    );
}

#[tokio::test]
async fn a_schedule_with_no_workflow_starts_nothing_and_is_no_error() {
    let clock = Clock::new(5).await;
    clock.dispatch();
    clock.look(MONDAY);
    clock.all_done(1).await;
    assert!(clock.runs().is_empty());
    let status = clock.status().await;
    assert_eq!(status["last_error"], Value::Null);
    assert_eq!(status["waiting_error"], Value::Null);
    assert_eq!(clock.next().await, [TUESDAY]);
}

#[tokio::test]
async fn a_time_that_the_owner_sets_during_a_look_stays() {
    let clock = Clock::new(5).await;
    // The owner's change comes right after the event, before the clock sets the next time.
    let owner = "CREATE TRIGGER owner AFTER INSERT ON received_events BEGIN
        UPDATE schedules SET at = '20:30', next_at = '2027-01-04T20:30:00.000Z'; END";
    clock.db().execute(owner, []).unwrap();
    clock.look(MONDAY);
    assert_eq!(clock.states().len(), 1);
    assert_eq!(clock.next().await, ["2027-01-04T20:30:00Z"]);
}

#[tokio::test]
async fn an_unknown_zone_is_skipped_and_the_other_schedules_go_on() {
    let clock = Clock::new(5).await;
    clock.add("08:00").await;
    clock.set_next(2, MONDAY);
    let lost = "UPDATE schedules SET zone = 'Europe/Atlantis' WHERE id = 1";
    clock.db().execute(lost, []).unwrap();
    clock.look(MONDAY);
    assert_eq!(clock.next().await, [MONDAY, TUESDAY]);
    assert_eq!(clock.states().len(), 1);
}

/// As after new zone data: what was saved by the old rules is an hour early.
#[tokio::test]
async fn a_next_time_by_old_zone_rules_is_corrected_before_it_comes() {
    let clock = Clock::new(5).await;
    clock.set_next(1, "2027-01-04T07:00:00Z");
    clock.look("2027-01-04T06:59:00Z");
    assert_eq!(clock.next().await, [MONDAY]);
    clock.look("2027-01-04T07:00:00Z");
    assert!(clock.states().is_empty());
}

/// As after new zone data and a stop: the first look comes between the old time and the true one.
#[tokio::test]
async fn new_zone_rules_and_a_stop_neither_skip_a_day_nor_run_it_twice() {
    let clock = Clock::new(5).await;
    clock.set_next(1, "2027-01-04T09:00:00Z");
    clock.look("2027-01-04T08:30:00Z");
    assert_eq!(clock.states().len(), 1);
    assert_eq!(clock.next().await, [TUESDAY]);
    clock.look("2027-01-04T09:00:00Z");
    assert_eq!(clock.states().len(), 1);

    clock.set_next(1, "2027-01-05T07:00:00Z");
    clock.look("2027-01-05T07:30:00Z");
    assert_eq!(clock.states().len(), 1);
    assert_eq!(clock.next().await, [TUESDAY]);
    clock.dispatch();
    clock.all_done(1).await;
    clock.look(TUESDAY);
    assert_eq!(clock.states().len(), 2);
    assert_eq!(clock.next().await, [WEDNESDAY]);
}

/// The old rules put the run of Monday at 07:00, and the new ones come before 08:00.
#[tokio::test]
async fn new_zone_rules_after_the_run_of_a_day_do_not_run_it_again() {
    let clock = Clock::new(5).await;
    clock.set_next(1, "2027-01-05T07:00:00Z");
    clock.look("2027-01-04T07:30:00Z");
    assert_eq!(clock.next().await, [TUESDAY]);
    clock.look(MONDAY);
    assert!(clock.states().is_empty());
    clock.look(TUESDAY);
    assert_eq!(clock.states().len(), 1);
}

#[tokio::test]
async fn a_look_by_a_clock_far_ahead_does_not_silence_the_schedule() {
    let clock = Clock::new(5).await;
    clock.look("2027-04-05T12:00:00Z");
    clock.look("2027-01-04T10:00:00Z");
    assert_eq!(clock.next().await, [TUESDAY]);
}

#[tokio::test]
async fn a_schedule_that_cannot_be_read_does_not_stop_those_of_the_other_spaces() {
    let clock = Clock::new(5).await;
    let body = json!({ "root_path": clock.fx.tmp.path().join("other"), "name": "Other" });
    let (_, other) = clock.fx.http("POST", "/api/v1/spaces", Some(body)).await;
    let uri = format!("/api/v1/spaces/{}/schedules", other["id"].as_str().unwrap());
    let time = json!({ "days": ["mon"], "at": "08:00", "zone": "Europe/Lisbon" });
    let (status, _) = clock.fx.http("POST", &uri, Some(time)).await;
    assert_eq!(status, StatusCode::OK);
    clock.set_next(2, MONDAY);
    // Whichever space is looked at first, one of the two comes after the broken one.
    for (broken, good) in [(1, 2), (2, 1)] {
        clock.set_next(good, MONDAY);
        let raised = clock.states().len();
        let days = "UPDATE schedules SET days = CASE id WHEN ?1 THEN 'broken' ELSE '[\"mon\"]' END";
        clock.db().execute(days, [broken]).unwrap();
        clock.look(MONDAY);
        assert_eq!(clock.states().len(), raised + 1, "{broken} is broken");
    }
}

#[tokio::test]
async fn a_schedule_waits_for_its_last_run_and_one_time_waits_at_most() {
    let clock = Clock::new(200).await;
    clock.turn_on(1).await;
    clock.dispatch();
    clock.look(MONDAY);
    wait_until(SOON, || clock.runs().len() == 1).await;
    // The row that says so comes just after the start of the run.
    let sql = "SELECT COUNT(*) FROM event_runs";
    let noted = || {
        let count = clock.db().query_row(sql, [], |row| row.get::<_, i64>(0));
        count.unwrap() == 1
    };
    wait_until(SOON, noted).await;
    clock.look(TUESDAY);
    clock.look(WEDNESDAY);
    assert_eq!(clock.states(), ["accepted", "accepted"]);
    clock.all_done(2).await;
    let runs = clock.runs();
    assert_eq!(ids(&runs), [format!("1@{MONDAY}"), format!("1@{TUESDAY}")]);
    assert!(Some(&runs[1].created_at) >= runs[0].finished_at.as_ref());
}

#[tokio::test]
async fn many_tasks_done_at_once_do_not_make_a_schedule_miss_its_run() {
    let clock = Clock::new(5).await;
    clock.turn_on(1).await;
    let task_done = "/extensions/polvo/events/polvo.task-done/workflows/report";
    let review = format!("{task_done}?agent_id=polvo");
    let read = clock.ok("GET", &review, None).await;
    let body = json!({ "agent_id": "polvo", "sha256": read["sha256"] });
    clock.ok("PUT", task_done, Some(body)).await;
    let done = |n: usize| {
        let event = ReceivedEvent {
            event: "polvo.task-done".parse().unwrap(),
            id: n.to_string(),
            conversation: format!("task-{n}"),
            from: "owner".to_string(),
            text: format!("The task {n} is done"),
            data: Value::Null,
            restricted: false,
        };
        raise_event(&clock.fx.turns, &clock.fx.space_id, &event).unwrap();
    };
    clock.dispatch();
    done(0);
    clock.all_done(1).await;
    // All but one of the runs of this hour, without the time that so many take.
    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    for n in 1..MAX_EVENT_RUNS_PER_HOUR {
        let sql = "INSERT INTO event_runs SELECT MIN(id), ?1, ?2 FROM received_events";
        clock.db().execute(sql, (format!("w{n}"), &now)).unwrap();
    }
    let tasks = MAX_EVENT_RUNS_PER_HOUR + 1;
    (1..=tasks).for_each(done);
    clock.all_done(tasks + 1).await;
    assert_eq!(clock.runs().len(), 1);
    assert!(clock.status().await["paused_until"].is_string());

    clock.look(MONDAY);
    clock.all_done(tasks + 2).await;
    let runs = clock.runs();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[1].input["id"], format!("1@{MONDAY}"));
}

#[tokio::test]
async fn the_limit_per_hour_counts_the_runs_of_schedules() {
    let clock = Clock::new(5).await;
    clock.turn_on(1).await;
    clock.dispatch();
    clock.look(MONDAY);
    clock.all_done(1).await;
    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    for n in 1..MAX_EVENT_RUNS_PER_HOUR {
        let sql = "INSERT INTO event_runs SELECT MIN(id), ?1, ?2 FROM received_events";
        clock.db().execute(sql, (format!("w{n}"), &now)).unwrap();
    }
    clock.look(TUESDAY);
    clock.all_done(2).await;
    assert_eq!(clock.runs().len(), 1);
    assert!(clock.status().await["paused_until"].is_string());
}
