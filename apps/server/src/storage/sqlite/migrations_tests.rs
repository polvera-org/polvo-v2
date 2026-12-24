use super::super::migration_name::parse_migration_file_name;
use super::*;
use crate::storage::Storage;
use tempfile::TempDir;

fn connect() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.pragma_update(None, "foreign_keys", "ON").unwrap();
    conn
}

/// Every table, index, trigger and view with the SQL that created it.
fn schema(conn: &Connection) -> Vec<(String, String, Option<String>)> {
    conn.prepare("SELECT type, name, sql FROM sqlite_master ORDER BY type, name")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// Tracking rows in the order they were written.
fn tracking_rows(conn: &Connection) -> Vec<(String, String)> {
    conn.prepare("SELECT name, applied_at FROM schema_migrations ORDER BY rowid")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn applied_in_order(conn: &Connection) -> Vec<String> {
    tracking_rows(conn).into_iter().map(|(n, _)| n).collect()
}

fn names(migrations: &[Migration]) -> Vec<&str> {
    migrations.iter().map(|m| m.name).collect()
}

/// Leaves the database as a build that only used `user_version` left it.
fn write_numbered_database(conn: &Connection, version: usize) {
    for name in &NUMBERED_MIGRATIONS[..version] {
        let migration = MIGRATIONS.iter().find(|m| m.name == *name).unwrap();
        conn.execute_batch(migration.sql).unwrap();
    }
    conn.pragma_update(None, "user_version", version as i64)
        .unwrap();
}

fn fresh() -> Connection {
    let conn = connect();
    apply_missing(&conn, MIGRATIONS).unwrap();
    conn
}

const FIRST: Migration = Migration {
    name: "202701010900_first",
    sql: "CREATE TABLE first (id INTEGER);",
};
const LATE: Migration = Migration {
    name: "202701011000_merged_late",
    sql: "CREATE TABLE merged_late (id INTEGER);",
};
const LAST: Migration = Migration {
    name: "202701011100_last",
    sql: "CREATE TABLE last (id INTEGER); INSERT INTO last VALUES (1);",
};

#[test]
fn embedded_migrations_are_in_filename_order_and_include_every_numbered_one() {
    let embedded = names(MIGRATIONS);
    assert!(embedded.is_sorted(), "{embedded:?}");
    assert!(NUMBERED_MIGRATIONS.is_sorted());
    for name in NUMBERED_MIGRATIONS {
        assert!(
            embedded.contains(&name),
            "{name} is missing: renaming it would run it again on existing databases"
        );
    }
}

#[test]
fn a_fresh_database_applies_every_migration_in_order() {
    let conn = fresh();
    assert_eq!(applied_in_order(&conn), names(MIGRATIONS));
}

#[test]
fn unused_tables_are_dropped_and_the_records_of_old_checkouts_stay() {
    let conn = connect();
    write_numbered_database(&conn, NUMBERED_MIGRATIONS.len());
    conn.execute(
        "INSERT INTO git_checkouts (id, lease_id, canonical_path, checkout_path, branch, base_commit, target_branch, owner_id, state, created_at)
         VALUES ('c', 'l', '/p', '/p/copy', 'b', 'abc', 'main', 'o', 'active', 'now')",
        [],
    )
    .unwrap();

    apply_missing(&conn, MIGRATIONS).unwrap();

    let tables: Vec<String> = schema(&conn)
        .into_iter()
        .filter(|(kind, _, _)| kind == "table")
        .map(|(_, name, _)| name)
        .collect();
    for gone in [
        "wiki_notes",
        "wiki_links",
        "wiki_index_state",
        "git_checkpoints",
    ] {
        assert!(!tables.contains(&gone.to_string()), "{gone} is still there");
    }
    for kept in ["git_leases", "git_checkouts", "git_deferred"] {
        assert!(tables.contains(&kept.to_string()), "{kept} is gone");
    }
    let rows: i64 = conn
        .query_row("SELECT COUNT(*) FROM git_checkouts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 1);
}

#[test]
fn the_plan_tables_are_dropped_with_the_runs_in_them() {
    let conn = connect();
    write_numbered_database(&conn, NUMBERED_MIGRATIONS.len());
    conn.execute_batch(
        "INSERT INTO spaces (id, name, project_dir, readonly_dir, created_at)
         VALUES ('s', 'Kept', '', '', 'now');
         INSERT INTO plan_runs (id, space_id, operation_id, dispatcher_agent_id, root_agent_id, ancestry_json, source_revision, source_bytes, status, created_at, updated_at)
         VALUES ('p', 's', 'op', 'polvo', 'polvo', '[]', 'rev', x'00', 'running', 'now', 'now');
         INSERT INTO plan_nodes (plan_run_id, node_id, phase, agent_id, title, depends_on_json, state, depth, ancestry_json)
         VALUES ('p', 'n1', 'build', 'polvo', 't', '[]', 'running', 0, '[]');",
    )
    .unwrap();

    apply_missing(&conn, MIGRATIONS).unwrap();

    let left: Vec<String> = schema(&conn)
        .into_iter()
        .map(|(_, name, _)| name)
        .filter(|name| name.contains("plan_"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    let spaces: i64 = conn
        .query_row("SELECT COUNT(*) FROM spaces", [], |r| r.get(0))
        .unwrap();
    assert_eq!(spaces, 1);
}

#[test]
fn a_git_account_keeps_only_its_host() {
    let conn = connect();
    write_numbered_database(&conn, NUMBERED_MIGRATIONS.len());
    let hosts = [
        ("github.com", "github.com"),
        (" https://GitHub.com/org/ ", "github.com"),
        ("git.example.com:8443/", "git.example.com:8443"),
    ];
    conn.pragma_update(None, "foreign_keys", false).unwrap();
    for (typed, _) in hosts {
        conn.execute(
            "INSERT INTO space_git_auth VALUES (?1, ?1, 'me', 'token', 'now', 'now')",
            [typed],
        )
        .unwrap();
    }

    apply_missing(&conn, MIGRATIONS).unwrap();

    for (typed, host) in hosts {
        let kept: String = conn
            .query_row(
                "SELECT provider_host FROM space_git_auth WHERE space_id = ?1",
                [typed],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(kept, host);
    }
}

#[test]
fn a_connection_from_before_webhooks_gets_its_own_token() {
    let conn = connect();
    let before = MIGRATIONS
        .iter()
        .position(|m| m.name == "202612240642_webhook_tokens_and_received_events")
        .unwrap();
    apply_missing(&conn, &MIGRATIONS[..before]).unwrap();
    conn.execute_batch(
        "INSERT INTO spaces (id, name, project_dir, readonly_dir, created_at)
         VALUES ('s', 'Space', '', '', 'now');
         INSERT INTO extension_connections VALUES ('s', 'slack', '{}', 'x', 'now', 'now');
         INSERT INTO extension_connections VALUES ('s', 'linear', '{}', 'x', 'now', 'now');",
    )
    .unwrap();

    apply_missing(&conn, MIGRATIONS).unwrap();

    let tokens: Vec<String> = conn
        .prepare("SELECT webhook_token FROM extension_connections WHERE extension_id <> 'polvo'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(tokens.len(), 2);
    assert!(tokens.iter().all(|token| token.len() == 64), "{tokens:?}");
    assert_ne!(tokens[0], tokens[1]);
}

#[test]
fn every_numbered_version_upgrades_to_the_fresh_schema() {
    let expected = schema(&fresh());
    for version in 0..=NUMBERED_MIGRATIONS.len() {
        let conn = connect();
        write_numbered_database(&conn, version);

        apply_missing(&conn, MIGRATIONS).unwrap_or_else(|e| panic!("from {version}: {e:#}"));

        assert_eq!(schema(&conn), expected, "from user_version {version}");
        assert_eq!(applied_in_order(&conn), names(MIGRATIONS));
    }
}

#[test]
fn upgrading_a_numbered_database_keeps_its_rows() {
    for version in 1..=NUMBERED_MIGRATIONS.len() {
        let conn = connect();
        write_numbered_database(&conn, version);
        conn.execute(
            "INSERT INTO spaces (id, name, project_dir, readonly_dir, created_at)
             VALUES ('s', 'Kept', '', '', 'now')",
            [],
        )
        .unwrap();

        apply_missing(&conn, MIGRATIONS).unwrap();

        let name: String = conn
            .query_row("SELECT name FROM spaces WHERE id = 's'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, "Kept", "from user_version {version}");
    }
}

#[test]
fn an_upgrade_stopped_after_any_step_continues_on_the_next_open() {
    let expected = schema(&fresh());
    for version in 0..=NUMBERED_MIGRATIONS.len() {
        for stop in version..=MIGRATIONS.len() {
            let conn = connect();
            write_numbered_database(&conn, version);
            // `stop == version` is a crash right after the table was created.
            ensure_tracking_table(&conn).unwrap();
            for migration in &MIGRATIONS[version..stop] {
                apply(&conn, migration).unwrap();
            }

            apply_missing(&conn, MIGRATIONS).unwrap();

            assert_eq!(schema(&conn), expected, "from {version}, stopped at {stop}");
            assert_eq!(applied_in_order(&conn), names(MIGRATIONS));
        }
    }
}

#[test]
fn older_builds_see_the_numbered_migrations_as_applied() {
    for version in 0..=NUMBERED_MIGRATIONS.len() {
        let conn = connect();
        write_numbered_database(&conn, version);
        apply_missing(&conn, MIGRATIONS).unwrap();
        assert_eq!(user_version(&conn).unwrap(), 11, "from {version}");
    }
}

#[test]
fn a_higher_user_version_still_opens() {
    let conn = connect();
    write_numbered_database(&conn, NUMBERED_MIGRATIONS.len());
    conn.pragma_update(None, "user_version", 12).unwrap();

    apply_missing(&conn, MIGRATIONS).unwrap();

    assert_eq!(applied_in_order(&conn), names(MIGRATIONS));
    assert_eq!(user_version(&conn).unwrap(), 12);
}

#[test]
fn a_migration_merged_late_runs_after_newer_ones_already_did() {
    let conn = connect();
    apply_missing(&conn, &[FIRST, LAST]).unwrap();

    apply_missing(&conn, &[FIRST, LATE, LAST]).unwrap();

    assert_eq!(
        applied_in_order(&conn),
        [FIRST.name, LAST.name, LATE.name],
        "only the missing one runs"
    );
    let rows: i64 = conn
        .query_row("SELECT COUNT(*) FROM last", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 1, "the newer migration must not run again");
}

#[test]
fn a_failing_migration_leaves_no_trace_and_is_retried() {
    let broken = Migration {
        name: LATE.name,
        sql: "CREATE TABLE merged_late (id INTEGER); INSERT INTO nowhere VALUES (1);",
    };
    let conn = connect();
    apply_missing(&conn, &[FIRST]).unwrap();
    let before = schema(&conn);

    let error = apply_missing(&conn, &[FIRST, broken, LAST]).unwrap_err();

    assert!(format!("{error:#}").contains(LATE.name), "{error:#}");
    assert_eq!(schema(&conn), before);
    assert_eq!(applied_in_order(&conn), [FIRST.name]);

    apply_missing(&conn, &[FIRST, LATE, LAST]).unwrap();
    assert_eq!(applied_in_order(&conn), [FIRST.name, LATE.name, LAST.name]);
}

#[test]
fn an_unknown_applied_migration_does_not_stop_the_open() {
    let conn = connect();
    apply_missing(&conn, &[FIRST, LATE]).unwrap();

    apply_missing(&conn, &[FIRST, LAST]).unwrap();

    assert_eq!(applied_in_order(&conn), [FIRST.name, LATE.name, LAST.name]);
}

#[test]
fn opening_a_database_again_changes_nothing() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("polvo.sqlite");
    drop(Storage::open(&path).unwrap());
    let watcher = Connection::open(&path).unwrap();
    let data_version = || -> i64 {
        watcher
            .query_row("PRAGMA data_version", [], |r| r.get(0))
            .unwrap()
    };
    let before = (data_version(), schema(&watcher), tracking_rows(&watcher));

    let store = Storage::open(&path).unwrap();

    let after = (data_version(), schema(&watcher), tracking_rows(&watcher));
    assert_eq!(after, before);
    drop(store);
}

#[test]
fn connections_that_open_one_new_database_together_apply_each_migration_once() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("polvo.sqlite");
    // Set WAL first: switching the journal mode does not wait for a lock.
    Connection::open(&path)
        .unwrap()
        .pragma_update(None, "journal_mode", "WAL")
        .unwrap();

    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| Storage::open(&path).unwrap());
        }
    });

    let conn = Connection::open(&path).unwrap();
    assert_eq!(applied_in_order(&conn), names(MIGRATIONS));
}

#[test]
fn migration_file_names_need_a_utc_timestamp_and_a_description() {
    assert_eq!(
        parse_migration_file_name("202601311530_add_thread_labels.sql"),
        Ok("202601311530_add_thread_labels")
    );
    for bad in [
        "0012_add_thread_labels.sql",
        "20260131_add_thread_labels.sql",
        "20260131153000_add_thread_labels.sql",
        "202613311530_add_thread_labels.sql",
        "202601312460_add_thread_labels.sql",
        "202601311530.sql",
        "202601311530_.sql",
        "202601311530_add__labels.sql",
        "202601311530_AddLabels.sql",
        "202601311530_add-labels.sql",
        "202601311530_add_thread_labels.txt",
        "README.md",
    ] {
        assert!(parse_migration_file_name(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_space_from_before_polvos_own_events_gets_their_connection() {
    let at = MIGRATIONS
        .iter()
        .position(|m| m.name.ends_with("_connect_polvos_own_extension"))
        .unwrap();
    let conn = connect();
    apply_missing(&conn, &MIGRATIONS[..at]).unwrap();
    let space = |id: &str| {
        let sql = "INSERT INTO spaces (id, name, project_dir, readonly_dir, created_at)
                   VALUES (?1, ?1, '', '', '')";
        conn.execute(sql, [id]).unwrap();
    };
    space("old");
    // What the space gave to a folder that someone named `polvo`.
    conn.execute(
        "INSERT INTO extension_connections
            (space_id, extension_id, settings_json, encrypted_credentials, created_at, updated_at)
         VALUES ('old', 'polvo', '{}', 'v1:secret', '', '')",
        [],
    )
    .unwrap();
    apply_missing(&conn, &MIGRATIONS[at..]).unwrap();
    space("new");
    let rows: Vec<(String, String, bool, Option<String>)> = conn
        .prepare(
            "SELECT space_id, encrypted_credentials, open_to_everyone, webhook_token
             FROM extension_connections WHERE extension_id = 'polvo' ORDER BY space_id",
        )
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let own = |space: &str| (space.to_string(), String::new(), true, None);
    assert_eq!(rows, [own("new"), own("old")]);
}
