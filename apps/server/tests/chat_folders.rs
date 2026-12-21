//! The files that the owner attaches to a chat, and its `/tmp`.

mod support;

use std::path::PathBuf;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use polvo::chat_folders::{attachments, create_tmp, remove_idle_tmp};
use polvo::runtime::TurnRequest;
use polvo::types::{RunId, RunOutcome, ThreadId};
use rusqlite::params;
use serde_json::Value;
use support::Fixture;
use tower::ServiceExt;

async fn attach(fx: &Fixture, thread: &str, name: &str, body: Vec<u8>) -> (StatusCode, Value) {
    let uri = format!(
        "/api/v1/spaces/{}/threads/{thread}/attachments?name={name}",
        fx.space_id
    );
    let request = Request::post(uri)
        .header(header::HOST, "127.0.0.1:4141")
        .header(header::ORIGIN, "http://127.0.0.1:4141")
        .header(header::AUTHORIZATION, format!("Bearer {}", fx.bearer))
        .body(Body::from(body))
        .unwrap();
    let response = fx.app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn prepare(fx: &Fixture) -> (String, Vec<(PathBuf, PathBuf)>) {
    let request = TurnRequest {
        space_id: fx.space_id.clone(),
        agent_id: "polvo".into(),
        thread_id: fx.thread_id.clone(),
        run_id: "one".into(),
        text: "hello".to_string(),
        ..Default::default()
    };
    let turn = fx.live_runtime().prepare_turn(&request).await.unwrap();
    let mounts = turn.env.sandbox.mounts;
    let mounts = mounts.into_iter().map(|m| (m.guest_path, m.host_path));
    (turn.system_prompt, mounts.collect())
}

#[tokio::test]
async fn an_attached_file_reaches_the_agent_of_the_chat() {
    let fx = Fixture::new(0);
    let thread = fx.thread_id.to_string();
    let (prompt, mounts) = prepare(&fx).await;
    assert!(!prompt.contains("/workspace/attachments"), "{prompt}");
    assert!(
        !mounts
            .iter()
            .any(|(guest, _)| guest.ends_with("attachments"))
    );

    // Larger than the 2 MiB that axum reads by default.
    let large = vec![0_u8; 3 * 1024 * 1024];
    let (status, answer) = attach(&fx, &thread, "my%20video.mp4", large.clone()).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["name"], "my-video.mp4");
    assert_eq!(answer["path"], "/workspace/attachments/my-video.mp4");
    let (_, second) = attach(&fx, &thread, "my%20video.mp4", b"other".to_vec()).await;
    assert_eq!(second["name"], "my-video-2.mp4");

    let folder = attachments(&fx.services.data_dir, &fx.thread_id);
    assert_eq!(std::fs::read(folder.join("my-video.mp4")).unwrap(), large);
    assert_eq!(
        std::fs::read(folder.join("my-video-2.mp4")).unwrap(),
        b"other"
    );
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);

    let (prompt, mounts) = prepare(&fx).await;
    assert!(prompt.contains("/workspace/attachments"), "{prompt}");
    let mounted = (
        "/workspace/attachments".into(),
        folder.canonicalize().unwrap(),
    );
    assert!(mounts.contains(&mounted), "{mounts:?}");
}

#[tokio::test]
async fn a_file_needs_a_name_and_a_chat_of_the_space() {
    let fx = Fixture::new(0);
    let (status, _) = attach(&fx, "thread_unknown", "a.txt", vec![1]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = attach(&fx, fx.thread_id.as_str(), "..", vec![1]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(!fx.services.data_dir.join("attachments").exists());
}

async fn picture(fx: &Fixture, thread: &str, name: &str) -> axum::response::Response {
    let uri = format!(
        "/api/v1/spaces/{}/threads/{thread}/attachments/{name}",
        fx.space_id
    );
    let request = Request::get(uri)
        .header(header::HOST, "127.0.0.1:4141")
        .header(header::AUTHORIZATION, format!("Bearer {}", fx.bearer))
        .body(Body::empty())
        .unwrap();
    fx.app.clone().oneshot(request).await.unwrap()
}

#[tokio::test]
async fn the_chat_shows_attached_pictures_and_nothing_else() {
    let fx = Fixture::new(0);
    let thread = fx.thread_id.to_string();
    attach(&fx, &thread, "shot.PNG", b"png".to_vec()).await;
    attach(&fx, &thread, "page.html", b"<script>".to_vec()).await;
    attach(&fx, &thread, "logo.svg", b"<svg/>".to_vec()).await;

    let response = picture(&fx, &thread, "shot.PNG").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "image/png");
    assert_eq!(
        response.headers()[header::X_CONTENT_TYPE_OPTIONS],
        "nosniff"
    );
    let bytes = axum::body::to_bytes(response.into_body(), 1024)
        .await
        .unwrap();
    assert_eq!(&bytes[..], b"png");

    for (thread, name) in [
        (thread.as_str(), "page.html"),
        (thread.as_str(), "logo.svg"),
        (thread.as_str(), "gone.png"),
        (thread.as_str(), "..%2Fother.png"),
        ("thread_unknown", "shot.PNG"),
    ] {
        let response = picture(&fx, thread, name).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{thread} {name}");
    }
}

#[tokio::test]
async fn the_tmp_of_a_chat_stays_until_5_minutes_after_its_last_turn() {
    let fx = Fixture::new(0);
    let data_dir = &fx.services.data_dir;
    let thread: &ThreadId = &fx.thread_id;
    let sent = fx
        .storage
        .enqueue_send(&fx.space_id, "test", &"r".into(), thread, "hi", "hash")
        .unwrap();
    let run: RunId = sent.ack.run_id;

    let (prompt, mounts) = prepare(&fx).await;
    let tmp = data_dir.join("tmp").join(thread.as_str());
    let mounted = ("/tmp".into(), tmp.canonicalize().unwrap());
    assert!(mounts.contains(&mounted), "{mounts:?}");
    assert!(prompt.contains("/tmp belongs to this chat"), "{prompt}");
    std::fs::write(tmp.join("shot.png"), "png").unwrap();

    // Its turn runs, then has just ended.
    remove_idle_tmp(data_dir, &fx.storage);
    assert!(tmp.join("shot.png").exists());
    fx.storage
        .record_run_finished(&fx.space_id, thread, &run, RunOutcome::Succeeded, None)
        .unwrap();
    remove_idle_tmp(data_dir, &fx.storage);
    assert!(tmp.join("shot.png").exists());

    let db = rusqlite::Connection::open(data_dir.join("polvo.sqlite3")).unwrap();
    let old = "2026-01-01T00:00:00.000Z";
    db.execute(
        "UPDATE runs SET finished_at = ?1 WHERE id = ?2",
        params![old, run],
    )
    .unwrap();
    remove_idle_tmp(data_dir, &fx.storage);
    assert!(!tmp.exists());

    create_tmp(data_dir, thread).unwrap();
    assert!(tmp.is_dir());
}
