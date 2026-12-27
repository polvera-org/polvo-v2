//! One logical agent has one `agents` row per space, whichever code path made it.

use polvo::storage::Storage;
use polvo::types::{AgentId, SpaceId, SpaceInfo};
use rusqlite::{Connection, params};
use tempfile::TempDir;

fn register(store: &Storage, tag: &str) -> SpaceId {
    let (rec, _) = store
        .register_or_open_space(
            &format!("/tmp/agent-rows-{tag}"),
            &format!("portable-{tag}"),
            tag,
            &"polvo".into(),
            "",
        )
        .unwrap();
    rec.id
}

fn space(store: &Storage, space_id: &SpaceId) -> SpaceInfo {
    store
        .list_spaces()
        .unwrap()
        .into_iter()
        .find(|s| s.id == *space_id)
        .unwrap()
}

fn agent_ids(store: &Storage, space_id: &SpaceId) -> Vec<String> {
    let mut ids: Vec<String> = space(store, space_id)
        .agents
        .into_iter()
        .map(|a| a.id.to_string())
        .collect();
    ids.sort();
    ids
}

fn polvo_pair() -> Vec<(AgentId, String)> {
    vec![("polvo".into(), "polvo".to_string())]
}

#[test]
fn sync_then_thread_reuses_the_synced_row() {
    let store = Storage::open_in_memory().unwrap();
    let space_id = register(&store, "a");

    store.sync_space_agents(&space_id, &polvo_pair()).unwrap();
    store
        .create_thread(&space_id, &"polvo".into(), "Main")
        .unwrap();
    store.sync_space_agents(&space_id, &polvo_pair()).unwrap();
    store
        .create_thread(&space_id, &"polvo".into(), "Second")
        .unwrap();

    assert_eq!(agent_ids(&store, &space_id), vec!["polvo"]);
    assert_eq!(space(&store, &space_id).threads.len(), 2);
}

#[test]
fn sync_renames_a_row() {
    let store = Storage::open_in_memory().unwrap();
    let space_id = register(&store, "a");

    for name in ["scribe", "Scribe"] {
        store
            .sync_space_agents(&space_id, &[("scribe".into(), name.to_string())])
            .unwrap();
    }

    let agents = space(&store, &space_id).agents;
    assert_eq!(agents.len(), 1);
    assert_eq!(agents[0].id, "scribe".into());
    assert_eq!(agents[0].name, "Scribe");
}

#[test]
fn two_spaces_each_list_their_own_polvo() {
    let store = Storage::open_in_memory().unwrap();
    let first = register(&store, "a");
    let second = register(&store, "b");

    for id in [&first, &second] {
        store.sync_space_agents(id, &polvo_pair()).unwrap();
        store.create_thread(id, &"polvo".into(), "Main").unwrap();
    }

    assert_eq!(agent_ids(&store, &first), vec!["polvo"]);
    assert_eq!(agent_ids(&store, &second), vec!["polvo"]);
    assert_eq!(space(&store, &first).threads[0].agent_id, "polvo".into());
    assert_eq!(space(&store, &second).threads[0].agent_id, "polvo".into());
}

/// The page takes the first agent of a listed space for its main agent.
#[test]
fn a_listed_space_names_its_main_agent_first() {
    let store = Storage::open_in_memory().unwrap();
    let first = register(&store, "a");
    let second = register(&store, "b");
    let team: Vec<(AgentId, String)> = ["zed", "ada"]
        .map(|id| (id.into(), id.to_string()))
        .to_vec();

    // The rows of the second space carry its id, as the first one owns the plain ones.
    for id in [&first, &second] {
        store.sync_space_agents(id, &team).unwrap();
        store.update_space_meta(id, "a", &"zed".into(), "").unwrap();
        let listed: Vec<AgentId> = space(&store, id).agents.into_iter().map(|a| a.id).collect();
        assert_eq!(listed, ["zed".into(), "ada".into()]);
    }

    // Only `polvo` of the second space carries its id: it is still sorted as `polvo`.
    let third = register(&store, "c");
    store
        .sync_space_agents(&third, &[("polvo".into(), "Polvo".to_string())])
        .unwrap();
    let mixed: Vec<(AgentId, String)> = ["zed", "sam", "polvo", "bea"]
        .map(|id| (id.into(), id.to_string()))
        .to_vec();
    let fourth = register(&store, "d");
    store.sync_space_agents(&fourth, &mixed).unwrap();
    store
        .update_space_meta(&fourth, "d", &"zed".into(), "")
        .unwrap();
    let listed: Vec<AgentId> = (space(&store, &fourth).agents.into_iter())
        .map(|a| a.id)
        .collect();
    assert_eq!(listed, ["zed", "bea", "polvo", "sam"].map(AgentId::from));
}

/// The row comes from the files of the space, so a chat of any other id is refused.
#[test]
fn a_chat_of_an_agent_without_a_row_is_refused_and_makes_no_row() {
    let store = Storage::open_in_memory().unwrap();
    let space_id = register(&store, "a");

    for chat in [
        store.create_thread(&space_id, &"brain".into(), "Notes"),
        store.main_thread(&space_id, &"brain".into()),
    ] {
        let refused = chat.unwrap_err().to_string();
        assert_eq!(refused, "This space has no agent `brain`");
    }
    assert!(!store.has_agent_row(&space_id, &"brain".into()).unwrap());
}

fn count(conn: &Connection, sql: &str, args: &[&str]) -> i64 {
    conn.query_row(sql, rusqlite::params_from_iter(args), |r| r.get(0))
        .unwrap()
}

fn text(conn: &Connection, sql: &str, args: &[&str]) -> String {
    conn.query_row(sql, rusqlite::params_from_iter(args), |r| r.get(0))
        .unwrap()
}

/// Makes the database look like one from a build that tracked `user_version`
/// and had not merged duplicate agent rows yet, so reopening runs the merge.
/// What later migrations add goes too, since reopening adds them again, and the plan tables
/// that a later one drops are back, empty: the merge reads them.
fn mark_as_written_before_the_merge(conn: &Connection) {
    for plan_tables in [
        include_str!("../migrations/sqlite/202612191617_plan_runs_nodes_and_attempts.sql"),
        include_str!("../migrations/sqlite/202612191639_plan_multi_attempt_and_fair_claiming.sql"),
        include_str!("../migrations/sqlite/202612191651_plan_revisions.sql"),
        include_str!("../migrations/sqlite/202612191706_plan_notification_resume_tracking.sql"),
    ] {
        conn.execute_batch(plan_tables).unwrap();
    }
    conn.execute_batch(
        "DROP TABLE schema_migrations; PRAGMA user_version = 10;
         ALTER TABLE provider_accounts DROP COLUMN models;
         ALTER TABLE messages DROP COLUMN step_outcome;
         ALTER TABLE messages DROP COLUMN from_thread_id;
         ALTER TABLE spaces DROP COLUMN task_changes_since;
         DROP INDEX idx_events_tool_started;
         DROP INDEX idx_events_tool_finished;
         DROP TABLE task_changes;
         DROP INDEX idx_runs_parent;
         ALTER TABLE runs DROP COLUMN parent_thread_id;
         ALTER TABLE runs DROP COLUMN parent_run_id;
         ALTER TABLE runs DROP COLUMN result_delivered_at;
         ALTER TABLE runs DROP COLUMN dismissed_at;
         DROP TABLE arms;
         DROP TABLE schedules;
         DROP TRIGGER connect_polvo_in_a_new_space;
         DROP TABLE event_subscriptions;
         DROP TABLE extension_senders;
         DROP TABLE extension_connections;
         DROP TABLE started_action_steps;
         DROP TABLE queued_messages;
         DROP TABLE event_runs;
         DROP TABLE received_events;
         DROP INDEX idx_threads_conversation;
         ALTER TABLE threads DROP COLUMN service;
         ALTER TABLE threads DROP COLUMN conversation;
         ALTER TABLE messages DROP COLUMN source_service;
         ALTER TABLE messages DROP COLUMN source_sender;",
    )
    .unwrap();
}

/// Inserts a row for every table that points at an agent, using `agent`.
fn insert_agent_references(conn: &Connection, space_id: &SpaceId, tag: &str, agent: &str) {
    let now = "2026-01-01T00:00:00.000Z";
    conn.execute(
        "INSERT INTO usage_records (dedupe_key, space_id, agent_id, thread_id, run_id, provider, account_alias, served_model, created_at)
         VALUES (?1, ?2, ?3, 't', 'r', 'p', 'a', 'm', ?4)",
        params![format!("usage-{tag}"), space_id, agent, now],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO proposals (id, space_id, agent_id, group_id, state, content_hash, created_at, updated_at)
         VALUES (?1, ?2, ?3, 'g', 'pending', 'h', ?4, ?4)",
        params![format!("prop-{tag}"), space_id, agent, now],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO proposal_notices (id, space_id, agent_id, proposal_id, decision, created_at)
         VALUES (?1, ?2, ?3, 'p', 'applied', ?4)",
        params![format!("notice-{tag}"), space_id, agent, now],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO git_deferred (id, space_id, owner_kind, owner_id, agent_id, paths_json, reason, created_at)
         VALUES (?1, ?2, 'run', 'r', ?3, '[]', 'x', ?4)",
        params![format!("deferred-{tag}"), space_id, agent, now],
    )
    .unwrap();
    conn.execute(
        "INSERT OR IGNORE INTO agent_profiles (profile_id, display_name, created_at, updated_at) VALUES ('prof', 'Prof', ?1, ?1)",
        params![now],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO space_agent_links (space_id, agent_id, profile_id, created_at) VALUES (?1, ?2, 'prof', ?3)",
        params![space_id, agent, now],
    )
    .unwrap();
}

#[test]
fn opening_a_database_with_duplicate_agent_rows_merges_them_and_keeps_every_reference() {
    let dir = TempDir::new().unwrap();
    let db = dir.path().join("polvo.sqlite");
    let (s1, s2) = {
        let store = Storage::open(&db).unwrap();
        (register(&store, "one"), register(&store, "two"))
    };

    // Rebuild what an older build wrote: both id forms in space one, a composite
    // `polvo` in space two (the plain id belongs to space one), and a second
    // duplicate pair in space two.
    {
        let conn = Connection::open(&db).unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        let now = "2026-01-01T00:00:00.000Z";
        let agents = [
            ("polvo".into(), s1.clone(), "polvo"),
            (format!("{s1}:polvo"), s1.clone(), "polvo"),
            (format!("{s1}:helper"), s1.clone(), "helper"),
            (format!("{s2}:polvo"), s2.clone(), "polvo"),
            ("scribe".to_string(), s2.clone(), "Scribe"),
            (format!("{s2}:scribe"), s2.clone(), "scribe"),
        ];
        for (id, space_id, name) in &agents {
            conn.execute(
                "INSERT INTO agents (id, space_id, name, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![id, space_id, name, now],
            )
            .unwrap();
        }
        let threads = [
            ("t1_plain", &s1, "polvo".to_string()),
            ("t1_dup", &s1, format!("{s1}:polvo")),
            ("t1_dup_2", &s1, format!("{s1}:polvo")),
            ("t1_helper", &s1, format!("{s1}:helper")),
            ("t2_polvo", &s2, format!("{s2}:polvo")),
            ("t2_scribe_plain", &s2, "scribe".to_string()),
            ("t2_scribe_dup", &s2, format!("{s2}:scribe")),
        ];
        for (id, space_id, agent) in &threads {
            conn.execute(
                "INSERT INTO threads (id, space_id, agent_id, title, created_at, updated_at) VALUES (?1, ?2, ?3, 'T', ?4, ?4)",
                params![id, space_id, agent, now],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO messages (id, space_id, thread_id, role, text, status, created_at, updated_at)
             VALUES ('m1', ?1, 't1_dup', 'user', 'hi', 'complete', ?2, ?2)",
            params![s1, now],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO runs (id, space_id, thread_id, agent_id, user_message_id, status, created_at)
             VALUES ('run_dup', ?1, 't1_dup', ?2, 'm1', 'succeeded', ?3)",
            params![s1, format!("{s1}:polvo"), now],
        )
        .unwrap();
        insert_agent_references(&conn, &s1, "one", &format!("{s1}:polvo"));
        insert_agent_references(&conn, &s2, "two", &format!("{s2}:polvo"));
        conn.execute(
            "UPDATE spaces SET main_agent_id = ?1 WHERE id = ?2",
            params![format!("{s1}:polvo"), s1],
        )
        .unwrap();
        mark_as_written_before_the_merge(&conn);
    }

    let store = Storage::open(&db).unwrap();
    let conn = Connection::open(&db).unwrap();
    conn.pragma_update(None, "foreign_keys", "ON").unwrap();

    // One row per agent per space; space two keeps its own `polvo`.
    assert_eq!(agent_ids(&store, &s1), vec!["helper", "polvo"]);
    assert_eq!(agent_ids(&store, &s2), vec!["polvo", "scribe"]);
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM agents", &[]), 4);
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM agents WHERE id = ?1",
            &[&format!("{s2}:polvo")]
        ),
        1,
        "space two polvo must not merge into space one"
    );
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM agents WHERE id = 'polvo' AND space_id = ?1",
            &[s1.as_str()]
        ),
        1
    );

    // No thread was lost and each one points at a surviving row of its own space.
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM threads", &[]), 7);
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM threads t
             JOIN agents a ON a.id = t.agent_id AND a.space_id = t.space_id",
            &[]
        ),
        7
    );
    for thread in ["t1_plain", "t1_dup", "t1_dup_2"] {
        assert_eq!(
            text(
                &conn,
                "SELECT agent_id FROM threads WHERE id = ?1",
                &[thread]
            ),
            "polvo"
        );
    }
    assert_eq!(
        text(
            &conn,
            "SELECT agent_id FROM threads WHERE id = 't2_scribe_dup'",
            &[]
        ),
        "scribe"
    );
    assert_eq!(
        text(
            &conn,
            "SELECT agent_id FROM threads WHERE id = 't2_polvo'",
            &[]
        ),
        format!("{s2}:polvo")
    );
    assert_eq!(space(&store, &s1).threads.len(), 4);
    assert_eq!(space(&store, &s2).threads.len(), 3);

    // The run and its message survived the delete (cascades must not fire).
    assert_eq!(
        text(&conn, "SELECT agent_id FROM runs WHERE id = 'run_dup'", &[]),
        "polvo"
    );
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM messages", &[]), 1);

    // Every other column that holds an agent id moved too, only inside space one.
    let moved = [
        "SELECT agent_id FROM usage_records WHERE dedupe_key = 'usage-one'",
        "SELECT agent_id FROM proposals WHERE id = 'prop-one'",
        "SELECT agent_id FROM proposal_notices WHERE id = 'notice-one'",
        "SELECT agent_id FROM git_deferred WHERE id = 'deferred-one'",
        "SELECT agent_id FROM space_agent_links WHERE space_id = ?1",
    ];
    for sql in moved {
        let args: Vec<&str> = if sql.contains("?1") {
            vec![s1.as_str()]
        } else {
            vec![]
        };
        assert_eq!(text(&conn, sql, &args), "polvo", "{sql}");
    }
    assert_eq!(
        text(
            &conn,
            "SELECT main_agent_id FROM spaces WHERE id = ?1",
            &[s1.as_str()]
        ),
        "polvo"
    );
    let untouched = format!("{s2}:polvo");
    let stay = [
        "SELECT agent_id FROM usage_records WHERE dedupe_key = 'usage-two'",
        "SELECT agent_id FROM proposals WHERE id = 'prop-two'",
        "SELECT agent_id FROM proposal_notices WHERE id = 'notice-two'",
        "SELECT agent_id FROM git_deferred WHERE id = 'deferred-two'",
        "SELECT agent_id FROM space_agent_links WHERE space_id = ?1",
    ];
    for sql in stay {
        let args: Vec<&str> = if sql.contains("?1") {
            vec![s2.as_str()]
        } else {
            vec![]
        };
        assert_eq!(text(&conn, sql, &args), untouched, "{sql}");
    }

    // Opening again changes nothing.
    drop(store);
    let again = Storage::open(&db).unwrap();
    assert_eq!(agent_ids(&again, &s1), vec!["helper", "polvo"]);
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM threads", &[]), 7);
}

#[test]
fn merging_keeps_the_threads_of_an_agent_whose_id_was_prefixed_twice() {
    let dir = TempDir::new().unwrap();
    let db = dir.path().join("polvo.sqlite");
    let space_id = {
        let store = Storage::open(&db).unwrap();
        register(&store, "one")
    };
    {
        let conn = Connection::open(&db).unwrap();
        for (i, id) in [
            "polvo".to_string(),
            format!("{space_id}:polvo"),
            format!("{space_id}:{space_id}:polvo"),
        ]
        .iter()
        .enumerate()
        {
            conn.execute(
                "INSERT INTO agents (id, space_id, name, created_at) VALUES (?1, ?2, 'polvo', 'now')",
                params![id, space_id],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO threads (id, space_id, agent_id, title, created_at, updated_at) VALUES (?1, ?2, ?3, 'T', 'now', 'now')",
                params![format!("t{i}"), space_id, id],
            )
            .unwrap();
        }
        mark_as_written_before_the_merge(&conn);
    }

    let store = Storage::open(&db).unwrap();

    assert_eq!(space(&store, &space_id).threads.len(), 3);
}

#[test]
fn merging_keeps_one_link_when_both_forms_were_linked() {
    let dir = TempDir::new().unwrap();
    let db = dir.path().join("polvo.sqlite");
    let space_id = {
        let store = Storage::open(&db).unwrap();
        register(&store, "one")
    };
    {
        let conn = Connection::open(&db).unwrap();
        let now = "2026-01-01T00:00:00.000Z";
        for id in ["polvo".to_string(), format!("{space_id}:polvo")] {
            conn.execute(
                "INSERT INTO agents (id, space_id, name, created_at) VALUES (?1, ?2, 'polvo', ?3)",
                params![id, space_id, now],
            )
            .unwrap();
            conn.execute(
                "INSERT OR IGNORE INTO agent_profiles (profile_id, display_name, created_at, updated_at) VALUES ('prof', 'Prof', ?1, ?1)",
                params![now],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO space_agent_links (space_id, agent_id, profile_id, created_at) VALUES (?1, ?2, 'prof', ?3)",
                params![space_id, id, now],
            )
            .unwrap();
        }
        mark_as_written_before_the_merge(&conn);
    }

    let store = Storage::open(&db).unwrap();

    assert_eq!(agent_ids(&store, &space_id), vec!["polvo"]);
    let conn = Connection::open(&db).unwrap();
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM space_agent_links WHERE space_id = ?1 AND agent_id = 'polvo'",
            &[space_id.as_str()]
        ),
        1
    );
    assert_eq!(
        count(&conn, "SELECT COUNT(*) FROM space_agent_links", &[]),
        1
    );
}
