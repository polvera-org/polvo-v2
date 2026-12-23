//! A chat loads its last messages, and older ones in pieces.

mod support;

use std::collections::HashSet;

use rusqlite::params;
use serde_json::{Value, json};
use support::Fixture;

const MESSAGES: usize = 25;

/// Three messages share each time, so every piece of ten ends between messages of one time.
fn time_of(message: usize) -> String {
    format!("2026-01-01T00:00:{:02}.000Z", message / 3)
}

/// A chat of 25 messages in runs of five. Each message has a tool call that starts at its time and
/// ends with a later message, and each run ends with a file result.
fn fill_chat(fx: &Fixture) {
    let db = rusqlite::Connection::open(fx.services.data_dir.join("polvo.sqlite3")).unwrap();
    let (space, thread) = (fx.space_id.as_str(), fx.thread_id.as_str());
    let agent: String = db
        .query_row(
            "SELECT agent_id FROM threads WHERE id = ?1",
            [thread],
            |row| row.get(0),
        )
        .unwrap();
    let mut cursor = 100;
    let mut event = |run: &str, kind: &str, data: Value, at: &str| {
        cursor += 1;
        db.execute(
            "INSERT INTO events (space_id, cursor, thread_id, run_id, kind, data_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![space, cursor, thread, run, kind, data.to_string(), at],
        )
        .unwrap();
    };
    for i in 0..MESSAGES {
        let (id, run, at) = (format!("m{i:02}"), format!("run{}", i / 5), time_of(i));
        let role = if i % 5 == 0 { "user" } else { "assistant" };
        db.execute(
            "INSERT INTO messages (id, space_id, thread_id, run_id, role, text, status, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?1, 'completed', ?6, ?6)",
            params![id, space, thread, run, role, at],
        )
        .unwrap();
        if i % 5 == 0 {
            db.execute(
                "INSERT INTO runs (id, space_id, thread_id, agent_id, user_message_id, status, outcome, created_at, finished_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'succeeded', 'succeeded', ?6, ?7)",
                params![run, space, thread, agent, id, at, time_of(i + 4)],
            )
            .unwrap();
        }
        let call = json!({ "tool_call_id": format!("t{i:02}"), "name": "bash", "input": {} });
        event(&run, "tool.started", call, &at);
        let end = json!({ "tool_call_id": format!("t{i:02}"), "is_error": false, "output": "ok" });
        event(&run, "tool.finished", end, &time_of(i + 4));
        if i % 5 == 4 {
            let files = json!({ "agent_id": "polvo", "items": [] });
            event(&run, "agent_files.synced", files, &at);
        }
    }
    db.execute("UPDATE spaces SET next_cursor = ?1", [cursor + 1])
        .unwrap();
}

async fn load(fx: &Fixture, query: &str) -> Value {
    let uri = format!(
        "/api/v1/spaces/{}/threads/{}{query}",
        fx.space_id, fx.thread_id
    );
    let (status, body) = fx.http("GET", &uri, None).await;
    assert!(status.is_success(), "{body}");
    body
}

fn ids(page: &Value, list: &str, id: &str) -> Vec<String> {
    let items = page[list].as_array().unwrap().iter();
    items
        .map(|item| item[id].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn the_pieces_of_a_chat_hold_every_message_tool_call_and_file_result_once() {
    let fx = Fixture::new(0);
    fill_chat(&fx);

    let mut page = load(&fx, "").await;
    assert!(page["context_summary"].is_object());
    let (mut messages, mut tools, mut runs, mut syncs) =
        (Vec::new(), Vec::new(), HashSet::new(), 0);
    loop {
        let here = ids(&page, "messages", "id");
        let runs_here: HashSet<String> = ids(&page, "runs", "id").into_iter().collect();
        assert!(here.len() <= 10 && !here.is_empty());
        // What a piece shows of a run has its run.
        for owned in ["messages", "tools", "file_syncs"] {
            for run in ids(&page, owned, "run_id") {
                assert!(runs_here.contains(&run), "{owned} of {run} came without it");
            }
        }
        for tool in page["tools"].as_array().unwrap() {
            assert_eq!(tool["output"], "ok", "a call lost its end: {tool}");
        }
        messages.splice(0..0, here.clone());
        tools.splice(0..0, ids(&page, "tools", "tool_call_id"));
        runs.extend(runs_here);
        syncs += page["file_syncs"].as_array().unwrap().len();
        if page["has_older"] == false {
            break;
        }
        page = load(&fx, &format!("?before={}", here[0])).await;
        assert!(page["context_summary"].is_null());
    }

    let all = fx
        .storage
        .get_thread_snapshot(&fx.space_id, &fx.thread_id)
        .unwrap();
    assert_eq!(all.messages.len(), MESSAGES);
    assert_eq!(
        messages,
        all.messages
            .iter()
            .map(|m| m.id.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        tools,
        all.tools
            .iter()
            .map(|t| t.tool_call_id.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(runs.len(), all.runs.len());
    assert_eq!(syncs, all.file_syncs.len());
    assert!(!all.has_older);
}

#[tokio::test]
async fn a_page_that_opens_its_stream_again_gets_all_from_its_oldest_message() {
    let fx = Fixture::new(0);
    fill_chat(&fx);

    let page = load(&fx, "?from=m07").await;
    let expected: Vec<String> = (7..MESSAGES).map(|i| format!("m{i:02}")).collect();
    assert_eq!(ids(&page, "messages", "id"), expected);
    assert_eq!(page["has_older"], true);
    // m06 has the time of m07, so its call comes with this piece and not with the one before.
    assert_eq!(ids(&page, "tools", "tool_call_id")[0], "t06");
    let before = load(&fx, "?before=m07").await;
    assert_eq!(ids(&before, "messages", "id").last().unwrap(), "m06");
    assert_eq!(ids(&before, "tools", "tool_call_id").last().unwrap(), "t05");

    let from_the_start = load(&fx, "?from=m00").await;
    assert_eq!(
        from_the_start["messages"].as_array().unwrap().len(),
        MESSAGES
    );
    assert_eq!(from_the_start["has_older"], false);

    // A message that is gone: the page starts again with the last ones.
    let last = load(&fx, "?from=gone").await;
    assert_eq!(
        ids(&last, "messages", "id"),
        ids(&load(&fx, "").await, "messages", "id")
    );
}
