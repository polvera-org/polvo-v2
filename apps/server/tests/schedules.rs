//! The owner adds, changes and removes the schedules of a space over HTTP.

mod support;

use axum::body::Body;
use chrono::{DateTime, Utc};
use http::{Request, StatusCode, header};
use polvo::spaces::schema::bootstrap_space;
use polvo::types::{EventSubscription, ScheduleId, SpaceId, StoredExtensionConnection};
use rusqlite::Connection;
use serde_json::{Value, json};
use support::Fixture;
use tower::ServiceExt;

fn uri(space_id: &SpaceId, id: Option<i64>) -> String {
    let id = id.map(|id| format!("/{id}")).unwrap_or_default();
    format!("/api/v1/spaces/{space_id}/schedules{id}")
}

fn weekdays_at(at: &str) -> Value {
    json!({ "days": ["mon", "tue", "wed", "thu", "fri"], "at": at, "zone": "Europe/Lisbon" })
}

/// Sends a request that works, and gives the schedules it answers with.
async fn ok(fx: &Fixture, method: &str, id: Option<i64>, body: Option<Value>) -> Vec<Value> {
    let (status, answer) = fx.http(method, &uri(&fx.space_id, id), body).await;
    assert_eq!(status, StatusCode::OK, "{method}: {answer}");
    answer["schedules"].as_array().unwrap().clone()
}

/// Sends a request that is refused, and gives the status and the code.
async fn refused(
    fx: &Fixture,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, String) {
    let (status, answer) = fx.http(method, uri, body).await;
    (
        status,
        answer["error"]["code"].as_str().unwrap().to_string(),
    )
}

/// Every route, with a body where it takes one.
fn every_route() -> [(&'static str, Option<i64>, Option<Value>); 4] {
    [
        ("GET", None, None),
        ("POST", None, Some(weekdays_at("09:00"))),
        ("PUT", Some(1), Some(weekdays_at("09:00"))),
        ("DELETE", Some(1), None),
    ]
}

#[tokio::test]
async fn a_schedule_is_added_changed_and_removed() {
    let fx = Fixture::new(0);
    assert!(ok(&fx, "GET", None, None).await.is_empty());

    let added = ok(&fx, "POST", None, Some(weekdays_at("08:00"))).await;
    assert_eq!(added.len(), 1);
    assert_eq!(added[0]["id"], 1);
    assert_eq!(added[0]["event"], "polvo.schedule-1");
    assert_eq!(added[0]["days"], weekdays_at("08:00")["days"]);
    assert_eq!(added[0]["at"], "08:00");
    assert_eq!(added[0]["zone"], "Europe/Lisbon");
    let next = |schedule: &Value| -> DateTime<Utc> {
        schedule["next_at"].as_str().unwrap().parse().unwrap()
    };
    assert!(next(&added[0]) > Utc::now());
    assert_eq!(ok(&fx, "GET", None, None).await, added);

    let changed = ok(&fx, "PUT", Some(1), Some(weekdays_at("20:30"))).await;
    assert_eq!(changed[0]["at"], "20:30");
    assert_eq!(changed[0]["event"], "polvo.schedule-1");
    assert_ne!(next(&changed[0]), next(&added[0]));
    assert!(next(&changed[0]) > Utc::now());

    assert!(ok(&fx, "DELETE", Some(1), None).await.is_empty());
    let gone = (StatusCode::NOT_FOUND, "schedule_not_found".to_string());
    for (method, id, body) in every_route().into_iter().skip(2) {
        assert_eq!(
            refused(&fx, method, &uri(&fx.space_id, id), body).await,
            gone
        );
    }
    // The number of a removed schedule is not used again, or the new one would be its event.
    let next = ok(&fx, "POST", None, Some(weekdays_at("08:00"))).await;
    assert_eq!(next[0]["id"], 2);
}

fn database(fx: &Fixture) -> Connection {
    Connection::open(fx.services.data_dir.join("polvo.sqlite3")).unwrap()
}

#[tokio::test]
async fn the_same_time_again_does_not_skip_a_run_that_is_due() {
    let fx = Fixture::new(0);
    ok(&fx, "POST", None, Some(weekdays_at("08:00"))).await;
    let due = "2026-01-05T08:00:00.000Z";
    let set = "UPDATE schedules SET next_at = ?1";
    database(&fx).execute(set, [due]).unwrap();

    let mut same = weekdays_at("8:00");
    same["days"].as_array_mut().unwrap().reverse();
    let saved = ok(&fx, "PUT", Some(1), Some(same)).await;
    assert_eq!(saved[0]["next_at"], "2026-01-05T08:00:00Z");

    let mut other_days = weekdays_at("08:00");
    other_days["days"] = json!(["mon"]);
    let mut other_zone = weekdays_at("08:00");
    other_zone["zone"] = json!("Asia/Tokyo");
    for changed in [weekdays_at("08:01"), other_days, other_zone] {
        ok(&fx, "PUT", Some(1), Some(weekdays_at("08:00"))).await;
        database(&fx).execute(set, [due]).unwrap();
        let saved = ok(&fx, "PUT", Some(1), Some(changed)).await;
        let next: DateTime<Utc> = saved[0]["next_at"].as_str().unwrap().parse().unwrap();
        assert!(next > Utc::now(), "{saved:?}");
    }
}

#[tokio::test]
async fn a_zone_that_the_computer_lost_is_a_problem_of_that_schedule_only() {
    let fx = Fixture::new(0);
    for at in ["08:00", "20:00"] {
        ok(&fx, "POST", None, Some(weekdays_at(at))).await;
    }
    let lost = "UPDATE schedules SET zone = 'Europe/Atlantis' WHERE id = 1";
    database(&fx).execute(lost, []).unwrap();

    let listed = ok(&fx, "GET", None, None).await;
    assert_eq!(listed[0]["zone"], "Europe/Atlantis");
    let problem = listed[0]["problem"].as_str().unwrap();
    assert!(problem.contains("`Europe/Atlantis`"), "{problem}");
    assert_eq!(listed[1].get("problem"), None);

    let repaired = ok(&fx, "PUT", Some(1), Some(weekdays_at("08:00"))).await;
    assert_eq!(repaired[0].get("problem"), None);
}

#[tokio::test]
async fn a_wrong_time_is_refused_and_changes_nothing() {
    let fx = Fixture::new(0);
    let before = ok(&fx, "POST", None, Some(weekdays_at("08:00"))).await;
    let wrong = [
        json!({ "days": [], "at": "08:00", "zone": "UTC" }),
        json!({ "days": ["mon"], "at": "25:00", "zone": "UTC" }),
        json!({ "days": ["mon"], "at": "08:00", "zone": "Europe/Atlantis" }),
    ];
    for body in wrong {
        for (method, id) in [("POST", None), ("PUT", Some(1))] {
            let answer = refused(&fx, method, &uri(&fx.space_id, id), Some(body.clone())).await;
            let expected = (StatusCode::BAD_REQUEST, "invalid_schedule".to_string());
            assert_eq!(answer, expected, "{method} {body}");
        }
    }
    assert_eq!(ok(&fx, "GET", None, None).await, before);
}

#[tokio::test]
async fn every_route_needs_the_login() {
    let fx = Fixture::new(0);
    let before = ok(&fx, "POST", None, Some(weekdays_at("08:00"))).await;
    for (method, id, body) in every_route() {
        let request = Request::builder()
            .method(method)
            .uri(uri(&fx.space_id, id))
            .header(header::HOST, "127.0.0.1:4141")
            .header(header::ORIGIN, "http://127.0.0.1:4141")
            .header(header::CONTENT_TYPE, "application/json")
            .body(body.map_or(Body::empty(), |json| Body::from(json.to_string())))
            .unwrap();
        let answer = fx.app.clone().oneshot(request).await.unwrap();
        assert_eq!(answer.status(), StatusCode::UNAUTHORIZED, "{method}");
    }
    assert_eq!(ok(&fx, "GET", None, None).await, before);
}

#[tokio::test]
async fn no_route_reaches_the_schedules_of_another_space() {
    let fx = Fixture::new(0);
    let before = ok(&fx, "POST", None, Some(weekdays_at("08:00"))).await;
    let folder = fx.tmp.path().join("other");
    bootstrap_space(&folder, "Other").unwrap();
    let (other, _) = (fx.storage)
        .register_or_open_space(
            &folder.to_string_lossy(),
            "other",
            "Other",
            &"polvo".into(),
            "",
        )
        .unwrap();

    let (_, listed) = fx.http("GET", &uri(&other.id, None), None).await;
    assert_eq!(listed["schedules"], json!([]));
    let not_there = (StatusCode::NOT_FOUND, "schedule_not_found".to_string());
    for (method, id, body) in every_route().into_iter().skip(2) {
        let answer = refused(&fx, method, &uri(&other.id, id), body).await;
        assert_eq!(answer, not_there, "{method}");
    }
    let (status, _) = fx
        .http("POST", &uri(&other.id, None), Some(weekdays_at("10:00")))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ok(&fx, "GET", None, None).await, before);

    let no_space = (StatusCode::NOT_FOUND, "space_not_found".to_string());
    for (method, id, body) in every_route() {
        let answer = refused(&fx, method, &uri(&"nowhere".into(), id), body).await;
        assert_eq!(answer, no_space, "{method}");
    }
}

#[tokio::test]
async fn removing_a_schedule_turns_off_the_workflows_of_its_event_only() {
    let fx = Fixture::new(0);
    for at in ["08:00", "20:00"] {
        ok(&fx, "POST", None, Some(weekdays_at(at))).await;
    }
    let polvo = ScheduleId(1).event().extension;
    fx.storage
        .change_extension_connection(&fx.space_id, &polvo, |_| {
            anyhow::Ok(StoredExtensionConnection {
                settings_json: "{}".to_string(),
                encrypted_credentials: String::new(),
            })
        })
        .unwrap();
    for id in [1, 2] {
        let subscription = EventSubscription {
            event: ScheduleId(id).event(),
            workflow: "report".parse().unwrap(),
            agent_id: "polvo".into(),
            approved_sha256: "hash".to_string(),
        };
        let saved = (fx.storage).save_event_subscription(&fx.space_id, &subscription, &[]);
        assert!(saved.unwrap());
    }

    ok(&fx, "DELETE", Some(1), None).await;

    let rules = fx.storage.event_rules(&fx.space_id, &polvo).unwrap();
    let left: Vec<_> = rules.unwrap().subscriptions;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].event, ScheduleId(2).event());
}
