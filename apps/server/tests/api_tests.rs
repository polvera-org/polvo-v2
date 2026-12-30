mod support;

use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Body;
use http::{Request, StatusCode, header};
use polvo::auth::sha256_hex;
use polvo::runtime::ScriptedRuntime;
use polvo::types::{
    ApiErrorEnvelope, AuthStatus, CancelAck, CommandRequest, DelegationsResponse, EventEnvelope,
    OwnerProfileResponse, QueuedAck, QueuedMessage, RunState, SendAck, SpaceId, TaskListResponse,
    ThreadId, ThreadSnapshot, ToolImage,
};
use serde_json::{Value, json};
use support::Server;
use tower::ServiceExt;

const WAIT: std::time::Duration = std::time::Duration::from_secs(2);

struct TestHarness {
    server: Server,
    space1: SpaceId,
    thread1: ThreadId,
    space2: SpaceId,
    thread2: ThreadId,
}

impl TestHarness {
    fn new(dev_mode: bool, delay_ms: u64) -> Self {
        let runtime = Arc::new(ScriptedRuntime::new(delay_ms));
        let server = Server::start(runtime, dev_mode);
        let (dir, storage) = (&server.tmp, &server.storage);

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

        Self {
            server,
            space1: s1.id,
            thread1: t1,
            space2: s2.id,
            thread2: t2,
        }
    }

    fn host(&self) -> &'static str {
        "127.0.0.1:4141"
    }

    async fn send_req(&self, req: Request<Body>) -> (StatusCode, http::HeaderMap, Vec<u8>) {
        let resp = self.server.app.clone().oneshot(req).await.expect("oneshot");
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
        .header(header::AUTHORIZATION, format!("Bearer {}", h.server.bearer))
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
        .header(header::AUTHORIZATION, format!("Bearer {}", h.server.bearer))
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
        .header(header::AUTHORIZATION, format!("Bearer {}", h.server.bearer))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(bad_payload.to_string()))
        .unwrap();
    let (status3, _, body3) = h.send_req(req3).await;
    assert_eq!(status3, StatusCode::CONFLICT);
    let err3: ApiErrorEnvelope = serde_json::from_slice(&body3).unwrap();
    assert_eq!(err3.error.code, "request_conflict");

    // A different request_id while the run is still active: the message waits, with no run of its own.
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
        .header(header::AUTHORIZATION, format!("Bearer {}", h.server.bearer))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(concurrent_payload.to_string()))
        .unwrap();
    let (status4, _, body4) = h.send_req(req4).await;
    assert_eq!(status4, StatusCode::OK);
    let ack4: QueuedAck = serde_json::from_slice(&body4).unwrap();
    assert_eq!(ack4.queued.text, "second concurrent prompt");

    // Verify only one run exists in the snapshot.
    let snap = h
        .server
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
        .header(header::AUTHORIZATION, format!("Bearer {}", h.server.bearer))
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
        .header(header::AUTHORIZATION, format!("Bearer {}", h.server.bearer))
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
        .header(header::AUTHORIZATION, format!("Bearer {}", h.server.bearer))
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
    assert!(
        h.server
            .storage
            .get_thread_snapshot(&h.space2, &h.thread2)
            .is_ok()
    );
}

#[tokio::test]
async fn stream_sends_only_what_happens_after_it_opens() {
    let h = TestHarness::new(false, 0);
    let send = |thread: &ThreadId, text: &str| {
        let sent = h
            .server
            .storage
            .enqueue_send(&h.space1, "owner", &text.into(), thread, text, text)
            .unwrap();
        for event in sent.events {
            h.server.storage.event_streams.publish(event);
        }
    };

    send(&h.thread1, "before");
    let before = h
        .server
        .storage
        .get_thread_snapshot(&h.space1, &h.thread1)
        .unwrap();
    let mut stream = h.server.open_stream(&h.space1).await;
    let other = h
        .server
        .storage
        .create_thread(&h.space1, &before.thread.agent_id, "Other")
        .unwrap();
    send(&other.id, "after");

    let event = stream.next(WAIT).await.unwrap().unwrap();
    assert_eq!(event.kind, "message.created");
    assert_eq!(event.data["text"], "after");
    assert_eq!(event.cursor, before.cursor + 1);
}

#[tokio::test]
async fn stream_ends_when_its_client_falls_behind() {
    let h = TestHarness::new(false, 0);
    let mut stream = h.server.open_stream(&h.space1).await;
    for cursor in 1..=1_000 {
        h.server.storage.event_streams.publish(EventEnvelope {
            v: 1,
            space_id: h.space1.clone(),
            cursor,
            thread_id: h.thread1.clone(),
            run_id: None,
            kind: "message.delta".into(),
            created_at: String::new(),
            data: json!({}),
        });
    }
    assert_eq!(stream.next(WAIT).await, Ok(None));
}

#[tokio::test]
async fn stream_ends_when_its_session_ends() {
    let h = TestHarness::new(false, 0);
    let token = "session-token";
    h.server
        .storage
        .create_auth_session(
            &sha256_hex(token),
            "owner",
            chrono::Utc::now() + chrono::Duration::days(1),
        )
        .unwrap();
    let cookie = format!("polvo_session={token}");
    let mut stream = h
        .server
        .open_stream_with(&h.space1, header::COOKIE, &cookie)
        .await;
    let event = |cursor| EventEnvelope {
        v: 1,
        space_id: h.space1.clone(),
        cursor,
        thread_id: h.thread1.clone(),
        run_id: None,
        kind: "message.created".into(),
        created_at: String::new(),
        data: json!({ "text": "private" }),
    };
    h.server.storage.event_streams.publish(event(1));
    assert_eq!(stream.next(WAIT).await.unwrap().unwrap().cursor, 1);

    h.server.storage.end_auth_sessions(None).unwrap();
    h.server.storage.event_streams.publish(event(2));
    assert_eq!(stream.next(WAIT).await, Ok(None));
}

#[tokio::test]
async fn restart_marks_active_runs_interrupted() {
    let h = TestHarness::new(false, 0);
    let res = h
        .server
        .storage
        .enqueue_send(
            &h.space1,
            "owner",
            &"r_restart".into(),
            &h.thread1,
            "work",
            "hash_r",
        )
        .unwrap();
    let run_id = res.ack.run_id;

    // Simulate server restart.
    let emitted = h.server.storage.mark_interrupted_on_startup().unwrap();
    assert_eq!(emitted.len(), 1);
    assert_eq!(emitted[0].kind, "run.finished");
    assert_eq!(emitted[0].data["outcome"], "interrupted");
    assert_eq!(emitted[0].data["error"]["code"], "server_restarted");

    let snap = h
        .server
        .storage
        .get_thread_snapshot(&h.space1, &h.thread1)
        .unwrap();
    let run = snap.runs.iter().find(|r| r.id == run_id).unwrap();
    assert_eq!(run.status, RunState::Interrupted);
    assert_eq!(run.error.as_ref().unwrap().code, "server_restarted");
}

#[tokio::test]
async fn login_host_origin_and_query_credentials() {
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
        .header(header::AUTHORIZATION, format!("Bearer {}", h.server.bearer))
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
        .header(header::AUTHORIZATION, format!("Bearer {}", h.server.bearer))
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
        .uri(format!("/api/v1/health?token={}", h.server.bearer))
        .header(header::HOST, h.host())
        .body(Body::empty())
        .unwrap();
    let (s, _, _) = h.send_req(req_query_cred).await;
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
    let _: QueuedAck = serde_json::from_str(&read_json("send-ack.queued.json")).unwrap();
    let changed: EventEnvelope =
        serde_json::from_str(&read_json("event.queue.changed.json")).unwrap();
    let _: Vec<QueuedMessage> = serde_json::from_value(changed.data["queued"].clone()).unwrap();
    let _: CommandRequest = serde_json::from_str(&read_json("cancel.json")).unwrap();
    let _: CancelAck = serde_json::from_str(&read_json("cancel-ack.json")).unwrap();
    let _: AuthStatus = serde_json::from_str(&read_json("auth.status.json")).unwrap();
    let _: polvo::types::ArmsResponse = serde_json::from_str(&read_json("arms.list.json")).unwrap();
    let _: polvo::types::WorkbenchesResponse =
        serde_json::from_str(&read_json("arms.workbenches.json")).unwrap();
    let _: polvo::types::ArmCodeResponse =
        serde_json::from_str(&read_json("arms.code.json")).unwrap();
    let _: polvo::types::JoinRequest = serde_json::from_str(&read_json("arms.join.json")).unwrap();
    let _: polvo::types::JoinResponse =
        serde_json::from_str(&read_json("arms.joined.json")).unwrap();
    let _: OwnerProfileResponse = serde_json::from_str(&read_json("profile.json")).unwrap();
    let _: TaskListResponse = serde_json::from_str(&read_json("tasks.list.json")).unwrap();
    let _: DelegationsResponse = serde_json::from_str(&read_json("delegations.list.json")).unwrap();
    let _: polvo::types::WorkflowRunsResponse =
        serde_json::from_str(&read_json("workflows.runs.json")).unwrap();
    let _: polvo::types::RunTrace = serde_json::from_str(&read_json("trace.json")).unwrap();
    let snapshot: ThreadSnapshot = serde_json::from_str(&read_json("snapshot.json")).unwrap();

    // The event and the snapshot carry the same file results, with exactly the fields Polvo writes.
    let synced: EventEnvelope =
        serde_json::from_str(&read_json("event.agent_files.synced.json")).unwrap();
    let mut written = serde_json::to_value(&snapshot.file_syncs[0]).unwrap();
    let run_id = written.as_object_mut().unwrap().remove("run_id");
    assert_eq!(run_id, synced.run_id.map(|id| json!(id)));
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
        "event.agents.changed.json",
        "event.arms.changed.json",
        "event.files.changed.json",
        "event.limits.changed.json",
        "event.tasks.changed.json",
        "event.workflows.changed.json",
        "event.projects.changed.json",
    ] {
        let ev: EventEnvelope = serde_json::from_str(&read_json(ev_file)).unwrap();
        assert_eq!(ev.v, 1);
    }

    let finished: EventEnvelope =
        serde_json::from_str(&read_json("event.tool.finished.json")).unwrap();
    let images: Vec<ToolImage> = serde_json::from_value(finished.data["images"].clone()).unwrap();
    assert_eq!(images.len(), 1);

    for err_file in [
        "error.unauthorized.json",
        "error.too_many_attempts.json",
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
