use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Body;
use http::{Request, StatusCode, header};
use polvo::auth::AuthService;
use polvo::events::EventHub;
use polvo::http::{AppState, build_router};
use polvo::plans::TURN_HOOKS;
use polvo::runtime::ScriptedRuntime;
use polvo::storage::Storage;
use polvo::turns::Turns;
use polvo::types::{
    ApiErrorEnvelope, CancelAck, CommandRequest, EventEnvelope, HealthResponse, SendAck,
    ThreadSnapshot,
};
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;

struct TestHarness {
    _dir: TempDir,
    app: axum::Router,
    storage: Storage,
    bearer: String,
    pairing_code: String,
    port: u16,
    space1: String,
    thread1: String,
    space2: String,
    thread2: String,
}

impl TestHarness {
    fn new(dev_mode: bool, delay_ms: u64) -> Self {
        let dir = TempDir::new().expect("tempdir");
        let port = 4141u16;
        let (auth, pairing_code) =
            AuthService::initialize(dir.path(), port, dev_mode).expect("auth init");
        let bearer = auth.install_key().to_string();
        let storage = Storage::open(&dir.path().join("polvo.sqlite3")).expect("storage open");

        let proj1 = dir.path().join("s1_proj");
        let ro1 = dir.path().join("s1_ro");
        let proj2 = dir.path().join("s2_proj");
        let ro2 = dir.path().join("s2_ro");
        std::fs::create_dir_all(&proj1).unwrap();
        std::fs::create_dir_all(&ro1).unwrap();
        std::fs::create_dir_all(&proj2).unwrap();
        std::fs::create_dir_all(&ro2).unwrap();

        let (s1, t1) = storage
            .upsert_dev_space("s1", &proj1.to_string_lossy(), &ro1.to_string_lossy())
            .expect("upsert s1");
        let (s2, t2) = storage
            .upsert_dev_space("s2", &proj2.to_string_lossy(), &ro2.to_string_lossy())
            .expect("upsert s2");

        let hub = EventHub::new();
        let wiki_index = polvo::wiki::WikiIndexManager::new(dir.path().join("wiki-index"));
        let secrets = polvo::broker::SecretStore::open_or_create(dir.path()).expect("secrets");
        let turns = Turns::new(
            storage.clone(),
            hub.clone(),
            Arc::new(ScriptedRuntime::new(delay_ms)),
            TURN_HOOKS,
        );
        let state = AppState {
            storage: storage.clone(),
            auth,
            hub,
            turns,
            wiki_index,
            secrets,
            oauth: polvo::oauth::OAuthHub::new(dir.path().to_path_buf()),
            broker: None,
            data_dir_writable: true,
            runtime_mode: "scripted".to_string(),
            web_dist_dir: dir.path().join("dist"),
        };

        let app = build_router(state);
        Self {
            _dir: dir,
            app,
            storage,
            bearer,
            pairing_code,
            port,
            space1: s1.id,
            thread1: t1,
            space2: s2.id,
            thread2: t2,
        }
    }

    fn host(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    async fn send_req(&self, req: Request<Body>) -> (StatusCode, http::HeaderMap, Vec<u8>) {
        let resp = self.app.clone().oneshot(req).await.expect("oneshot");
        let status = resp.status();
        let headers = resp.headers().clone();
        let body = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
            .await
            .expect("body bytes");
        (status, headers, body.to_vec())
    }
}

#[tokio::test]
async fn lost_ack_resend_and_request_conflict() {
    let h = TestHarness::new(false, 200);
    let payload = json!({
        "v": 1,
        "command": "send",
        "space_id": h.space1,
        "thread_id": h.thread1,
        "request_id": "q1",
        "text": "hello world"
    });

    let req1 = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/spaces/{}/commands", h.space1))
        .header(header::HOST, h.host())
        .header(header::AUTHORIZATION, format!("Bearer {}", h.bearer))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(payload.to_string()))
        .unwrap();
    let (status1, _, body1) = h.send_req(req1).await;
    assert_eq!(status1, StatusCode::OK);
    let ack1: SendAck = serde_json::from_slice(&body1).unwrap();

    // Resend exact same request_id + payload (simulating lost ack while run may still be active).
    let req2 = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/spaces/{}/commands", h.space1))
        .header(header::HOST, h.host())
        .header(header::AUTHORIZATION, format!("Bearer {}", h.bearer))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(payload.to_string()))
        .unwrap();
    let (status2, _, body2) = h.send_req(req2).await;
    assert_eq!(status2, StatusCode::OK);
    let ack2: SendAck = serde_json::from_slice(&body2).unwrap();
    assert_eq!(ack1, ack2);

    // Same request_id, different payload -> 409 request_conflict.
    let bad_payload = json!({
        "v": 1,
        "command": "send",
        "space_id": h.space1,
        "thread_id": h.thread1,
        "request_id": "q1",
        "text": "different text"
    });
    let req3 = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/spaces/{}/commands", h.space1))
        .header(header::HOST, h.host())
        .header(header::AUTHORIZATION, format!("Bearer {}", h.bearer))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(bad_payload.to_string()))
        .unwrap();
    let (status3, _, body3) = h.send_req(req3).await;
    assert_eq!(status3, StatusCode::CONFLICT);
    let err3: ApiErrorEnvelope = serde_json::from_slice(&body3).unwrap();
    assert_eq!(err3.error.code, "request_conflict");

    // Different request_id while run is still active -> 409 run_active with run_id.
    let concurrent_payload = json!({
        "v": 1,
        "command": "send",
        "space_id": h.space1,
        "thread_id": h.thread1,
        "request_id": "q2",
        "text": "second concurrent prompt"
    });
    let req4 = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/spaces/{}/commands", h.space1))
        .header(header::HOST, h.host())
        .header(header::AUTHORIZATION, format!("Bearer {}", h.bearer))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(concurrent_payload.to_string()))
        .unwrap();
    let (status4, _, body4) = h.send_req(req4).await;
    assert_eq!(status4, StatusCode::CONFLICT);
    let err4: ApiErrorEnvelope = serde_json::from_slice(&body4).unwrap();
    assert_eq!(err4.error.code, "run_active");
    assert_eq!(err4.error.run_id.as_deref(), Some(ack1.run_id.as_str()));

    // Verify only one run exists in the snapshot.
    let snap = h
        .storage
        .get_thread_snapshot(&h.space1, &h.thread1)
        .unwrap();
    assert_eq!(snap.runs.len(), 1);
}

#[tokio::test]
async fn cross_space_thread_returns_404_without_leak() {
    let h = TestHarness::new(false, 0);

    // Seed a secret message in s1/t1.
    let send_s1 = json!({
        "v": 1,
        "command": "send",
        "space_id": h.space1,
        "thread_id": h.thread1,
        "request_id": "secret_q",
        "text": "TOP_SECRET_TRANSCRIPT_TEXT"
    });
    let req = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/spaces/{}/commands", h.space1))
        .header(header::HOST, h.host())
        .header(header::AUTHORIZATION, format!("Bearer {}", h.bearer))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(send_s1.to_string()))
        .unwrap();
    let (status, _, _) = h.send_req(req).await;
    assert_eq!(status, StatusCode::OK);

    // Try to access t1 via s2 snapshot.
    let req_snap = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/spaces/{}/threads/{}", h.space2, h.thread1))
        .header(header::HOST, h.host())
        .header(header::AUTHORIZATION, format!("Bearer {}", h.bearer))
        .body(Body::empty())
        .unwrap();
    let (snap_status, _, snap_body) = h.send_req(req_snap).await;
    assert_eq!(snap_status, StatusCode::NOT_FOUND);
    let snap_text = String::from_utf8_lossy(&snap_body);
    assert!(!snap_text.contains("TOP_SECRET_TRANSCRIPT_TEXT"));

    // Try to send command referencing t1 to s2.
    let cross_send = json!({
        "v": 1,
        "command": "send",
        "space_id": h.space2,
        "thread_id": h.thread1,
        "request_id": "cross_q",
        "text": "should fail"
    });
    let req_cmd = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/spaces/{}/commands", h.space2))
        .header(header::HOST, h.host())
        .header(header::AUTHORIZATION, format!("Bearer {}", h.bearer))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(cross_send.to_string()))
        .unwrap();
    let (cmd_status, _, cmd_body) = h.send_req(req_cmd).await;
    assert_eq!(cmd_status, StatusCode::NOT_FOUND);
    let cmd_text = String::from_utf8_lossy(&cmd_body);
    assert!(!cmd_text.contains("TOP_SECRET_TRANSCRIPT_TEXT"));
    let err: ApiErrorEnvelope = serde_json::from_slice(&cmd_body).unwrap();
    assert_eq!(err.error.code, "thread_not_found");

    // Sanity check s2/t2 still exists.
    assert!(h.storage.get_thread_snapshot(&h.space2, &h.thread2).is_ok());
}

#[tokio::test]
async fn strict_cursor_replay_and_gap_reset() {
    let h = TestHarness::new(false, 0);

    let res = h
        .storage
        .enqueue_send(&h.space1, "owner", "r1", &h.thread1, "hello", "hash1")
        .unwrap();
    assert_eq!(res.events.len(), 2);
    let max_cursor = res.events.last().unwrap().cursor;
    assert_eq!(max_cursor, 2);

    // Replaying after=1 returns ONLY cursor 2 (strictly greater, no duplicates).
    match h.storage.get_events_after(&h.space1, 1).unwrap() {
        polvo::storage::EventsReplay::Events(evts) => {
            assert_eq!(evts.len(), 1);
            assert_eq!(evts[0].cursor, 2);
        }
        polvo::storage::EventsReplay::Reset { .. } => panic!("expected events"),
    }

    // Replaying after=2 returns empty.
    match h.storage.get_events_after(&h.space1, 2).unwrap() {
        polvo::storage::EventsReplay::Events(evts) => assert!(evts.is_empty()),
        polvo::storage::EventsReplay::Reset { .. } => panic!("expected empty events"),
    }

    // Ahead cursor -> stream.reset.
    match h.storage.get_events_after(&h.space1, 99).unwrap() {
        polvo::storage::EventsReplay::Reset {
            reason,
            current_cursor,
        } => {
            assert_eq!(reason, "cursor_ahead");
            assert_eq!(current_cursor, 2);
        }
        _ => panic!("expected reset"),
    }

    // Expired cursor -> stream.reset.
    rusqlite::Connection::open(h._dir.path().join("polvo.sqlite3"))
        .unwrap()
        .execute(
            "UPDATE spaces SET min_cursor = 2 WHERE id = ?1",
            [&h.space1],
        )
        .unwrap();
    match h.storage.get_events_after(&h.space1, 1).unwrap() {
        polvo::storage::EventsReplay::Reset {
            reason,
            current_cursor,
        } => {
            assert_eq!(reason, "cursor_expired");
            assert_eq!(current_cursor, 2);
        }
        _ => panic!("expected reset"),
    }

    // Verify SSE endpoint emits stream.reset frame for expired cursor.
    let sse_req = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/spaces/{}/events?after=1", h.space1))
        .header(header::HOST, h.host())
        .header(header::AUTHORIZATION, format!("Bearer {}", h.bearer))
        .body(Body::empty())
        .unwrap();
    let resp = h.app.clone().oneshot(sse_req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let mut body = resp.into_body();
    let chunk = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        std::future::poll_fn(|cx| {
            axum::body::HttpBody::poll_frame(std::pin::Pin::new(&mut body), cx)
        }),
    )
    .await
    .expect("sse frame timeout")
    .expect("some frame")
    .expect("ok frame");
    let bytes = chunk.into_data().unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("stream.reset"), "got sse frame: {text}");
}

#[tokio::test]
async fn restart_marks_active_runs_interrupted() {
    let h = TestHarness::new(false, 0);
    let res = h
        .storage
        .enqueue_send(
            &h.space1,
            "owner",
            "r_restart",
            &h.thread1,
            "work",
            "hash_r",
        )
        .unwrap();
    let run_id = res.ack.run_id;

    // Simulate server restart.
    let emitted = h.storage.mark_interrupted_on_startup().unwrap();
    assert_eq!(emitted.len(), 1);
    assert_eq!(emitted[0].kind, "run.finished");
    assert_eq!(emitted[0].data["outcome"], "interrupted");
    assert_eq!(emitted[0].data["error"]["code"], "server_restarted");

    let snap = h
        .storage
        .get_thread_snapshot(&h.space1, &h.thread1)
        .unwrap();
    let run = snap.runs.iter().find(|r| r.id == run_id).unwrap();
    assert_eq!(run.status, "interrupted");
    assert_eq!(run.error.as_ref().unwrap().code, "server_restarted");
}

#[tokio::test]
async fn auth_host_origin_and_one_time_pairing() {
    let h = TestHarness::new(false, 0);

    // Missing credential -> 401.
    let req_unauth = Request::builder()
        .method("GET")
        .uri("/api/v1/health")
        .header(header::HOST, h.host())
        .body(Body::empty())
        .unwrap();
    let (s, _, b) = h.send_req(req_unauth).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let err: ApiErrorEnvelope = serde_json::from_slice(&b).unwrap();
    assert_eq!(err.error.code, "unauthorized");

    // Bad Host -> 403.
    let req_bad_host = Request::builder()
        .method("GET")
        .uri("/api/v1/health")
        .header(header::HOST, "evil.example:4141")
        .header(header::AUTHORIZATION, format!("Bearer {}", h.bearer))
        .body(Body::empty())
        .unwrap();
    let (s, _, b) = h.send_req(req_bad_host).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let err: ApiErrorEnvelope = serde_json::from_slice(&b).unwrap();
    assert_eq!(err.error.code, "forbidden_origin");

    // Bad Origin on non-GET -> 403.
    let req_bad_origin = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/spaces/{}/commands", h.space1))
        .header(header::HOST, h.host())
        .header(header::ORIGIN, "https://evil.example")
        .header(header::AUTHORIZATION, format!("Bearer {}", h.bearer))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{}"))
        .unwrap();
    let (s, _, b) = h.send_req(req_bad_origin).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let err: ApiErrorEnvelope = serde_json::from_slice(&b).unwrap();
    assert_eq!(err.error.code, "forbidden_origin");

    // Credentials in query param -> 401.
    let req_query_cred = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/health?token={}", h.bearer))
        .header(header::HOST, h.host())
        .body(Body::empty())
        .unwrap();
    let (s, _, _) = h.send_req(req_query_cred).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // Pairing code works once and sets HttpOnly; SameSite=Strict cookie.
    let pair_body = json!({ "code": h.pairing_code }).to_string();
    let req_pair1 = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/pair")
        .header(header::HOST, h.host())
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(pair_body.clone()))
        .unwrap();
    let (s, headers, _) = h.send_req(req_pair1).await;
    assert_eq!(s, StatusCode::OK);
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(set_cookie.contains("polvo_session="));
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("SameSite=Strict"));

    // Cookie authenticates subsequent request.
    let cookie_pair = set_cookie.split(';').next().unwrap();
    let req_health = Request::builder()
        .method("GET")
        .uri("/api/v1/health")
        .header(header::HOST, h.host())
        .header(header::COOKIE, cookie_pair)
        .body(Body::empty())
        .unwrap();
    let (s, _, body) = h.send_req(req_health).await;
    assert_eq!(s, StatusCode::OK);
    let health_text = String::from_utf8_lossy(&body);
    assert!(!health_text.contains("/Users"));
    assert!(!health_text.contains(&h.bearer));
    let health: HealthResponse = serde_json::from_slice(&body).unwrap();
    assert_eq!(health.v, 1);

    // Reusing pairing code fails -> 401.
    let req_pair2 = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/pair")
        .header(header::HOST, h.host())
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(pair_body))
        .unwrap();
    let (s, _, _) = h.send_req(req_pair2).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[test]
fn contract_v1_examples_deserialize() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let examples_dir = manifest_dir.join("../../contracts/v1/examples");

    let read_json = |name: &str| -> String {
        std::fs::read_to_string(examples_dir.join(name))
            .unwrap_or_else(|e| panic!("failed to read {name}: {e}"))
    };

    let _: CommandRequest = serde_json::from_str(&read_json("send.json")).unwrap();
    let _: SendAck = serde_json::from_str(&read_json("send-ack.json")).unwrap();
    let _: CommandRequest = serde_json::from_str(&read_json("cancel.json")).unwrap();
    let _: CancelAck = serde_json::from_str(&read_json("cancel-ack.json")).unwrap();
    let snapshot: ThreadSnapshot = serde_json::from_str(&read_json("snapshot.json")).unwrap();

    // The event and the snapshot carry the same file results, with exactly the fields Polvo writes.
    let synced: EventEnvelope =
        serde_json::from_str(&read_json("event.agent_files.synced.json")).unwrap();
    let mut written = serde_json::to_value(&snapshot.file_syncs[0]).unwrap();
    let run_id = written.as_object_mut().unwrap().remove("run_id");
    assert_eq!(run_id, synced.run_id.map(Value::from));
    assert_eq!(written, synced.data);

    for ev_file in [
        "event.run.queued.json",
        "event.run.started.json",
        "event.message.created.json",
        "event.message.delta.json",
        "event.message.completed.json",
        "event.tool.started.json",
        "event.tool.finished.json",
        "event.run.usage.json",
        "event.run.finished.json",
        "event.agent_files.synced.json",
        "event.stream.reset.json",
    ] {
        let ev: EventEnvelope = serde_json::from_str(&read_json(ev_file)).unwrap();
        assert_eq!(ev.v, 1);
    }

    for err_file in [
        "error.unauthorized.json",
        "error.forbidden_origin.json",
        "error.thread_not_found.json",
        "error.run_active.json",
        "error.request_conflict.json",
        "error.sandbox_unavailable.json",
        "error.provider_key_missing.json",
    ] {
        let err: ApiErrorEnvelope = serde_json::from_str(&read_json(err_file)).unwrap();
        assert_eq!(err.v, 1);
        let _: Value = serde_json::to_value(err).unwrap();
    }
}
