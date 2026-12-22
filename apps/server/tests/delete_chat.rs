//! Deleting a chat.

mod support;

use axum::http::StatusCode;
use polvo::chat_folders::{attachments, create_tmp, tool_images};
use polvo::types::{RunId, RunOutcome};
use support::Fixture;

#[tokio::test]
async fn a_chat_is_deleted_with_what_belongs_to_it_but_never_the_main_chat() {
    let fx = Fixture::new(0);
    let data_dir = &fx.services.data_dir;
    let thread = &fx.thread_id;
    let uri = format!("/api/v1/spaces/{}/threads/{thread}", fx.space_id);

    let main = fx
        .storage
        .create_thread(&fx.space_id, &"polvo".into(), "Main")
        .unwrap();
    let (status, body) = fx
        .http(
            "DELETE",
            &format!("/api/v1/spaces/{}/threads/{}", fx.space_id, main.id),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "main_chat_protected");

    // A chat whose turn has not ended stays.
    let sent = fx
        .storage
        .enqueue_send(&fx.space_id, "test", &"r".into(), thread, "hi", "hash")
        .unwrap();
    let run: RunId = sent.ack.run_id;
    let (status, body) = fx.http("DELETE", &uri, None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "run_active");

    fx.storage
        .record_run_finished(&fx.space_id, thread, &run, RunOutcome::Succeeded, None)
        .unwrap();
    let files = attachments(data_dir, thread);
    std::fs::create_dir_all(&files).unwrap();
    std::fs::write(files.join("notes.txt"), "notes").unwrap();
    let images = tool_images(data_dir, thread);
    std::fs::create_dir_all(&images).unwrap();
    std::fs::write(images.join("a.png"), "png").unwrap();
    let tmp = create_tmp(data_dir, thread).unwrap();

    let (status, _) = fx.http("DELETE", &uri, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(
        fx.storage
            .get_thread_snapshot(&fx.space_id, thread)
            .is_err()
    );
    assert!(!files.exists() && !images.exists() && !tmp.exists());
    let db = rusqlite::Connection::open(data_dir.join("polvo.sqlite3")).unwrap();
    let left: i64 = db
        .query_row(
            "SELECT (SELECT COUNT(*) FROM messages WHERE thread_id = ?1)
                  + (SELECT COUNT(*) FROM runs WHERE thread_id = ?1)
                  + (SELECT COUNT(*) FROM events WHERE thread_id = ?1)",
            [thread.as_str()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(left, 0);
    assert!(
        fx.storage
            .get_thread_snapshot(&fx.space_id, &main.id)
            .is_ok()
    );

    let (status, body) = fx.http("DELETE", &uri, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "thread_not_found");
}
