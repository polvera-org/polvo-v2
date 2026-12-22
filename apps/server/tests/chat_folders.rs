//! The files that the owner attaches to a chat, the pictures that its tools return, and its `/tmp`.

mod support;

use std::path::PathBuf;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use polvo::chat_folders::{attachments, create_tmp, keep_tool_image, remove_idle_tmp, tool_images};
use polvo::runtime::TurnRequest;
use polvo::types::{RunId, RunOutcome, ThreadId};
use rusqlite::params;
use serde_json::{Value, json};
use support::{Fixture, wait_until};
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

/// Reads a picture of a chat from `folder`: `attachments` or `tool-images`.
async fn picture(fx: &Fixture, thread: &str, folder: &str, name: &str) -> axum::response::Response {
    let uri = format!(
        "/api/v1/spaces/{}/threads/{thread}/{folder}/{name}",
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

    let response = picture(&fx, &thread, "attachments", "shot.PNG").await;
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
        let response = picture(&fx, thread, "attachments", name).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{thread} {name}");
    }
}

/// A whole PNG of 48 by 27 pixels.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAADAAAAAbAgMAAABHB+ThAAAADFBMVEUvgO3ymUr69esoLDSZfQWYAAAAF0lEQVR42mP4jwQYiOQAwSoYGOXg4wAANNu5RzKWm7QAAAAASUVORK5CYII=";

#[test]
fn a_picture_of_a_tool_is_kept_only_when_its_bytes_are_a_picture() {
    let data_dir = tempfile::tempdir().unwrap();
    let data_dir = data_dir.path();
    let chat = ThreadId::from("chat");
    let png = STANDARD.decode(PNG).unwrap();

    let refused: [(&str, String); 7] = [
        (
            "svg",
            STANDARD.encode("<svg><script>alert(1)</script></svg>"),
        ),
        (
            "svg in xml",
            STANDARD.encode("<?xml version=\"1.0\"?><svg/>"),
        ),
        (
            "page",
            STANDARD.encode("<!doctype html><script>alert(1)</script>"),
        ),
        ("cut in its header", STANDARD.encode(&png[..20])),
        (
            "cut before its end",
            STANDARD.encode(&png[..png.len() - 12]),
        ),
        ("not base64", "<svg/>".to_string()),
        (
            "too large",
            STANDARD.encode([png.clone(), vec![0; 4 << 20]].concat()),
        ),
    ];
    for (what, base64) in refused {
        assert_eq!(keep_tool_image(data_dir, &chat, &base64), None, "{what}");
    }
    assert!(!tool_images(data_dir, &chat).exists());

    let kept = keep_tool_image(data_dir, &chat, PNG).unwrap();
    assert_eq!((kept.width, kept.height), (48, 27));
    assert!(kept.name.ends_with(".png"), "{}", kept.name);
    assert_eq!(keep_tool_image(data_dir, &chat, PNG).as_ref(), Some(&kept));
    let folder = tool_images(data_dir, &chat);
    assert_eq!(std::fs::read(folder.join(&kept.name)).unwrap(), png);
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 1);
}

#[tokio::test]
async fn only_the_signed_in_owner_reads_the_pictures_of_a_chat_and_only_as_pictures() {
    let fx = Fixture::new(0);
    let data_dir = &fx.services.data_dir;
    let thread = fx.thread_id.to_string();
    let name = keep_tool_image(data_dir, &fx.thread_id, PNG).unwrap().name;
    let name = name.as_str();
    let other = fx
        .storage
        .create_thread(&fx.space_id, &"polvo".into(), "Other")
        .unwrap();
    let other = other.id.as_str();

    let response = picture(&fx, &thread, "tool-images", name).await;
    assert_eq!(response.status(), StatusCode::OK);
    let headers = response.headers();
    assert_eq!(headers[header::CONTENT_TYPE], "image/png");
    assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(headers[header::CONTENT_SECURITY_POLICY], "sandbox");
    let bytes = axum::body::to_bytes(response.into_body(), 1024).await;
    assert_eq!(bytes.unwrap(), STANDARD.decode(PNG).unwrap());

    // Files that exist, so only the checks of the name keep them in.
    std::fs::write(data_dir.join("outside.png"), "secret").unwrap();
    std::fs::write(data_dir.join("tool-images/outside.png"), "secret").unwrap();
    let folder = tool_images(data_dir, &fx.thread_id);
    std::fs::write(folder.join("logo.svg"), "<svg/>").unwrap();
    std::fs::write(folder.join("page.html"), "<script>").unwrap();
    let absolute = data_dir
        .join("outside.png")
        .to_string_lossy()
        .replace('/', "%2F");
    let sideways = format!("..%2F{thread}%2F{name}");
    for (chat, name) in [
        (thread.as_str(), "gone.png"),
        (&thread, "..%2Foutside.png"),
        (&thread, "..%2F..%2Foutside.png"),
        (&thread, "%2e%2e%2f%2e%2e%2foutside.png"),
        (&thread, "..%5C..%5Coutside.png"),
        (&thread, &absolute),
        (&thread, "logo.svg"),
        (&thread, "page.html"),
        (other, name),
        (other, &sideways),
        ("thread_unknown", name),
        ("..", "outside.png"),
    ] {
        let response = picture(&fx, chat, "tool-images", name).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{chat} {name}");
    }

    let uri = format!(
        "/api/v1/spaces/{}/threads/{thread}/tool-images/{name}",
        fx.space_id
    );
    for bearer in [None, Some("Bearer wrong")] {
        let mut request = Request::get(&uri).header(header::HOST, "127.0.0.1:4141");
        if let Some(bearer) = bearer {
            request = request.header(header::AUTHORIZATION, bearer);
        }
        let request = request.body(Body::empty()).unwrap();
        let response = fx.app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{bearer:?}");
    }
}

#[tokio::test]
async fn a_chat_shows_the_pictures_of_its_tools_while_it_runs_and_later() {
    let fx = Fixture::new(0);
    let mut stream = fx.open_stream(&fx.space_id).await;
    let command = json!({
        "v": 1, "command": "send", "space_id": fx.space_id, "thread_id": fx.thread_id,
        "request_id": "pictures", "text": "screenshots 2",
    });
    let uri = format!("/api/v1/spaces/{}/commands", fx.space_id);
    let (status, body) = fx.http("POST", &uri, Some(command)).await;
    assert!(status.is_success(), "{status} {body}");

    let mut streamed = Vec::new();
    loop {
        let event = stream.next(Duration::from_secs(10)).await.unwrap().unwrap();
        assert!(!event.data.to_string().contains(&PNG[..40]));
        match event.kind.as_str() {
            "tool.finished" if event.data.get("images").is_some() => {
                streamed.push(event.data["images"].clone());
            }
            "run.finished" => break,
            _ => {}
        }
    }

    let snapshot = || {
        fx.storage
            .get_thread_snapshot(&fx.space_id, &fx.thread_id)
            .unwrap()
    };
    wait_until(Duration::from_secs(5), || {
        snapshot().runs[0].finished_at.is_some()
    })
    .await;
    let tools = snapshot().tools;
    assert_eq!(tools.len(), 3);
    assert!(tools[0].images.is_empty());
    let saved: Vec<Value> = tools[1..].iter().map(|t| json!(t.images)).collect();
    assert_eq!(saved, streamed);
    let sizes = tools[1..]
        .iter()
        .map(|t| (t.images[0].width, t.images[0].height));
    assert_eq!(sizes.collect::<Vec<_>>(), [(48, 27), (27, 48)]);
    let folder = tool_images(&fx.services.data_dir, &fx.thread_id);
    assert!(
        tools[1..]
            .iter()
            .all(|t| folder.join(&t.images[0].name).is_file())
    );

    // The database has the names, never the pictures.
    let db = rusqlite::Connection::open(fx.services.data_dir.join("polvo.sqlite3")).unwrap();
    let with_bytes: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM events WHERE instr(data_json, ?1) > 0",
            [&PNG[..40]],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(with_bytes, 0);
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
