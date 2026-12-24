//! The turns and the changes of tasks that the Overview is made of.

mod support;

use http::StatusCode;
use polvo::types::{ActivityResponse, RunError, RunId, RunOutcome, ThreadId};
use rusqlite::{Connection, params};
use support::Fixture;

const SINCE: &str = "2026-12-09T03:00:00.000Z";

fn database(fx: &Fixture) -> Connection {
    Connection::open(fx.services.data_dir.join("polvo.sqlite3")).unwrap()
}

async fn activity(fx: &Fixture) -> ActivityResponse {
    let uri = format!("/api/v1/spaces/{}/activity?since={SINCE}", fx.space_id);
    let (status, body) = fx.http("GET", &uri, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    serde_json::from_value(body).unwrap()
}

/// A run in a chat of its own, with the times that it started and ended.
fn run(
    fx: &Fixture,
    outcome: Option<RunOutcome>,
    error: Option<RunError>,
    [start, end]: [&str; 2],
) -> (RunId, ThreadId) {
    let storage = &fx.storage;
    let thread = storage.create_thread(&fx.space_id, &"polvo".into(), "Chat");
    let thread_id = thread.unwrap().id;
    let request_id = uuid::Uuid::new_v4().to_string().into();
    let run_id = storage
        .enqueue_send(&fx.space_id, "owner", &request_id, &thread_id, "hi", "hash")
        .unwrap()
        .ack
        .run_id;
    storage
        .record_run_started(&fx.space_id, &thread_id, &run_id)
        .unwrap();
    if let Some(outcome) = outcome {
        storage
            .record_run_finished(&fx.space_id, &thread_id, &run_id, outcome, error)
            .unwrap();
    }
    let db = database(fx);
    db.execute(
        "UPDATE runs SET created_at = ?1, started_at = ?1,
                finished_at = CASE WHEN finished_at IS NULL THEN NULL ELSE ?2 END WHERE id = ?3",
        params![start, end, run_id],
    )
    .unwrap();
    db.execute(
        "UPDATE messages SET created_at = ?1, updated_at = ?1 WHERE run_id = ?2",
        params![start, run_id],
    )
    .unwrap();
    (run_id, thread_id)
}

#[tokio::test]
async fn turns_are_those_open_since_then_and_say_how_they_ended() {
    let fx = Fixture::new(0);
    let limit = RunError {
        code: "turn_failed".into(),
        message: "429 Too Many Requests".into(),
    };
    let done = Some(RunOutcome::Succeeded);
    run(
        &fx,
        done,
        None,
        ["2026-12-08T10:00:00.000Z", "2026-12-08T11:00:00.000Z"],
    );
    let (across, _) = run(
        &fx,
        done,
        None,
        ["2026-12-09T02:00:00.000Z", "2026-12-09T04:00:00.000Z"],
    );
    let (failed, thread_id) = run(
        &fx,
        Some(RunOutcome::Failed),
        Some(limit),
        ["2026-12-10T10:00:00.000Z", "2026-12-10T10:05:00.000Z"],
    );
    let (open, _) = run(&fx, None, None, ["2026-12-11T10:00:00.000Z", ""]);
    // Two answers: the turn was tried again.
    for key in ["first", "second"] {
        database(&fx)
            .execute(
                "INSERT INTO usage_records (dedupe_key, space_id, agent_id, thread_id, run_id,
                     provider, account_alias, served_model, input_tokens, output_tokens, created_at)
                 VALUES (?1, ?2, 'polvo', ?3, ?4, 'p', 'a', 'm', 1800, 210, ?5)",
                params![key, fx.space_id, thread_id, failed, SINCE],
            )
            .unwrap();
    }

    let turns = activity(&fx).await.turns;
    let ids: Vec<_> = turns.iter().map(|turn| &turn.run_id).collect();
    assert_eq!(ids, [&across, &failed, &open]);
    assert!(!turns[0].limit_reached);
    assert_eq!(turns[1].agent_id, "polvo".into());
    assert_eq!(turns[1].thread_id, thread_id);
    assert_eq!(turns[1].outcome, Some(RunOutcome::Failed));
    assert!(turns[1].limit_reached);
    assert_eq!(turns[1].tokens, Some(4020));
    assert_eq!(turns[2].tokens, None);
    assert_eq!(turns[2].ended_at, None);
    assert_eq!(turns[2].outcome, None);
}

#[tokio::test]
async fn a_turn_cut_off_by_a_restart_ends_at_its_last_sign_of_life() {
    let fx = Fixture::new(0);
    let start = "2026-12-10T22:00:00.000Z";
    let times = [start, ""];
    let (silent, _) = run(&fx, None, None, times);
    let (writing, _) = run(&fx, None, None, times);
    let (working, thread_id) = run(&fx, None, None, times);
    let call = serde_json::json!({ "tool_call_id": "t", "name": "bash", "input": {} });
    fx.storage
        .record_simple_event(
            &fx.space_id,
            &thread_id,
            Some(&working),
            "tool.started",
            &call,
        )
        .unwrap();
    fx.storage.mark_interrupted_on_startup().unwrap();
    let db = database(&fx);
    let [wrote, called] = ["2026-12-10T22:07:00.000Z", "2026-12-10T22:09:00.000Z"];
    db.execute(
        "UPDATE messages SET updated_at = ?1 WHERE run_id = ?2",
        params![wrote, writing],
    )
    .unwrap();
    db.execute(
        "UPDATE events SET created_at = ?1 WHERE kind = 'tool.started' AND run_id = ?2",
        params![called, working],
    )
    .unwrap();

    let turns = activity(&fx).await.turns;
    let ends: Vec<_> = [silent, writing, working]
        .iter()
        .map(|id| turns.iter().find(|turn| turn.run_id == *id).unwrap())
        .map(|turn| (turn.outcome, turn.ended_at.as_deref()))
        .collect();
    let cut_off = Some(RunOutcome::Interrupted);
    assert_eq!(
        ends,
        [
            (cut_off, Some(start)),
            (cut_off, Some(wrote)),
            (cut_off, Some(called))
        ]
    );
}

#[tokio::test]
async fn a_stopped_turn_waits_for_the_owner_until_he_dismisses_it() {
    let fx = Fixture::new(0);
    let times = ["2026-12-10T10:00:00.000Z", "2026-12-10T10:05:00.000Z"];
    let failed = Some(RunOutcome::Failed);
    let (first, thread_id) = run(&fx, failed, None, times);
    let (open, _) = run(&fx, None, None, [times[0], ""]);
    let handled = |turns: &[polvo::types::Turn], id: &RunId| {
        let turn = turns.iter().find(|turn| turn.run_id == *id);
        turn.unwrap().handled
    };
    assert!(!handled(&activity(&fx).await.turns, &first));

    let dismiss = |id: &RunId| format!("/api/v1/spaces/{}/runs/{id}/dismiss", fx.space_id);
    // A second time changes nothing.
    for _ in 0..2 {
        let (status, body) = fx.http("POST", &dismiss(&first), None).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    }
    assert!(handled(&activity(&fx).await.turns, &first));
    // A turn that still runs has no end to dismiss, and another space has no such turn.
    for uri in [
        dismiss(&open),
        format!("/api/v1/spaces/other/runs/{first}/dismiss"),
    ] {
        let (status, body) = fx.http("POST", &uri, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
        assert_eq!(body["error"]["code"], "run_not_found");
    }

    // The chat stops again: that turn waits for him anew.
    let request_id = uuid::Uuid::new_v4().to_string().into();
    let storage = &fx.storage;
    let again = storage
        .enqueue_send(&fx.space_id, "owner", &request_id, &thread_id, "go on", "h")
        .unwrap()
        .ack
        .run_id;
    storage
        .record_run_finished(&fx.space_id, &thread_id, &again, RunOutcome::Failed, None)
        .unwrap();
    let turns = activity(&fx).await.turns;
    assert!(handled(&turns, &first));
    assert!(!handled(&turns, &again));
}

#[tokio::test]
async fn a_stopped_turn_for_another_chat_waits_for_the_owner_until_that_chat_has_the_result() {
    let fx = Fixture::new(0);
    let times = ["2026-12-10T10:00:00.000Z", "2026-12-10T10:05:00.000Z"];
    let (parent, parent_thread) = run(&fx, Some(RunOutcome::Succeeded), None, times);
    let (given, _) = run(&fx, Some(RunOutcome::Failed), None, times);
    database(&fx)
        .execute(
            "UPDATE runs SET parent_thread_id = ?1, parent_run_id = ?2 WHERE id = ?3",
            params![parent_thread, parent, given],
        )
        .unwrap();
    let handled = |turns: Vec<polvo::types::Turn>| {
        let turn = turns.into_iter().find(|turn| turn.run_id == given);
        turn.unwrap().handled
    };
    assert!(!handled(activity(&fx).await.turns));
    fx.storage.mark_result_delivered(&given).unwrap();
    assert!(handled(activity(&fx).await.turns));
}

#[tokio::test]
async fn task_changes_keep_the_older_one_of_a_task_that_is_still_in_doing() {
    let fx = Fixture::new(0);
    let db = database(&fx);
    let old = "2026-11-20T10:00:00.000Z";
    let new = "2026-12-10T10:00:00.000Z";
    db.execute("UPDATE spaces SET task_changes_since = ?1", params![old])
        .unwrap();
    for (task, status, at) in [
        ("open", "doing", old),
        ("closed", "doing", old),
        ("long-done", "done", old),
        ("closed", "done", new),
    ] {
        db.execute(
            "INSERT INTO task_changes (space_id, task_id, title, status, actor, created_at)
             VALUES (?1, ?2, 'Title', ?3, 'owner', ?4)",
            params![fx.space_id, task, status, at],
        )
        .unwrap();
    }

    let found = activity(&fx).await;
    assert_eq!(found.counting_since.as_deref(), Some(old));
    let rows: Vec<_> = found
        .task_changes
        .iter()
        .map(|change| format!("{} {}", change.task_id, change.status.as_str()))
        .collect();
    assert_eq!(rows, ["open doing", "closed done"]);
}

#[tokio::test]
async fn a_moment_that_is_no_time_is_refused() {
    let fx = Fixture::new(0);
    let uri = format!("/api/v1/spaces/{}/activity?since=monday", fx.space_id);
    let (status, _) = fx.http("GET", &uri, None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
