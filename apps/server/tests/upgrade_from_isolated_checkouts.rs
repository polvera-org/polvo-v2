use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use polvo::events::EventHub;
use polvo::runtime::{ScriptedRuntime, TurnRequest};
use polvo::spaces::leftover_checkouts::find_leftover_checkouts;
use polvo::spaces::spawn_runtime_turn;
use polvo::storage::Storage;
use rusqlite::{Connection, params};
use tempfile::TempDir;

fn register_space(storage: &Storage, project: &Path) -> String {
    let (space, _) = storage
        .register_or_open_space(
            &project.to_string_lossy(),
            &project.to_string_lossy(),
            "Upgraded",
            "polvo",
            "model",
        )
        .unwrap();
    space.id
}

fn count(conn: &Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
        row.get(0)
    })
    .unwrap()
}

/// The state an older version left when it stopped with one turn running and one waiting for it.
fn record_waiting_turn(db: &Path, space_id: &str, thread_id: &str, run_id: &str, project: &str) {
    let conn = Connection::open(db).unwrap();
    conn.execute(
        "INSERT INTO git_leases (id, canonical_path, space_id, owner_kind, owner_id, mode, checkout_path, state, created_at)
         VALUES ('lease_1', ?1, ?2, 'chat', 'other-run', 'live', ?1, 'held', 'now')",
        params![project, space_id],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO git_deferred (id, space_id, owner_kind, owner_id, run_id, thread_id, agent_id, text, paths_json, reason, created_at)
         VALUES ('gdef_1', ?1, 'chat', ?2, ?2, ?3, 'polvo', 'hello', '[]', 'uncommitted files', 'now')",
        params![space_id, run_id, thread_id],
    )
    .unwrap();
}

#[tokio::test]
async fn waiting_turn_from_an_earlier_version_ends_at_startup_and_frees_its_thread() {
    let tmp = TempDir::new().unwrap();
    let db = tmp.path().join("polvo.sqlite3");
    let project = tmp.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let (space_id, thread_id, run_id) = {
        let storage = Storage::open(&db).unwrap();
        let space_id = register_space(&storage, &project);
        let thread_id = storage
            .create_thread(&space_id, "polvo", "Chat")
            .unwrap()
            .id;
        let sent = storage
            .enqueue_send(&space_id, "owner", "q1", &thread_id, "hello", "h1")
            .unwrap();
        (space_id, thread_id, sent.ack.run_id)
    };
    record_waiting_turn(
        &db,
        &space_id,
        &thread_id,
        &run_id,
        &project.to_string_lossy(),
    );

    let storage = Storage::open(&db).unwrap();
    storage.mark_interrupted_on_startup().unwrap();

    let snapshot = storage.get_thread_snapshot(&space_id, &thread_id).unwrap();
    assert_eq!(snapshot.runs[0].status, "interrupted");
    assert_eq!(snapshot.messages[0].text, "hello");

    let next = storage
        .enqueue_send(&space_id, "owner", "q2", &thread_id, "again", "h2")
        .unwrap();
    let next_run = next.ack.run_id.clone();
    spawn_runtime_turn(
        storage.clone(),
        EventHub::new(),
        Arc::new(ScriptedRuntime::new(0)),
        TurnRequest {
            space_id: space_id.clone(),
            agent_id: next.agent_id,
            thread_id: thread_id.clone(),
            run_id: next.ack.run_id,
            text: "again".to_string(),
            project_dir: next.project_dir,
            readonly_dir: next.readonly_dir,
            ..Default::default()
        },
    );
    let next_status = || {
        let snapshot = storage.get_thread_snapshot(&space_id, &thread_id).unwrap();
        let run = snapshot.runs.into_iter().find(|run| run.id == next_run);
        run.unwrap().status
    };
    for _ in 0..500 {
        if next_status() == "succeeded" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(next_status(), "succeeded");

    let conn = Connection::open(&db).unwrap();
    assert_eq!(count(&conn, "git_deferred"), 1);
    assert_eq!(count(&conn, "git_leases"), 1);
}

#[test]
fn leftover_checkouts_are_listed_and_kept() {
    let tmp = TempDir::new().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let storage = Storage::open(&root.join("polvo.sqlite3")).unwrap();
    let present = root.join("present");
    std::fs::create_dir_all(&present).unwrap();
    register_space(&storage, &present);
    register_space(&storage, &root.join("moved-away"));
    register_space(&storage, &root.join("never-copied"));

    let copies: Vec<PathBuf> = [
        "moved-away/lease_c",
        "present/lease_a",
        "present/lease_b",
        "not-a-space/lease_d",
    ]
    .iter()
    .map(|name| root.join(".polvo-git-checkouts").join(name))
    .collect();
    for copy in &copies {
        std::fs::create_dir_all(copy).unwrap();
        std::fs::write(copy.join("kept.txt"), "unmerged work\n").unwrap();
    }

    assert_eq!(find_leftover_checkouts(&storage), copies[..3]);

    for copy in &copies {
        assert_eq!(
            std::fs::read_to_string(copy.join("kept.txt")).unwrap(),
            "unmerged work\n"
        );
    }
}
