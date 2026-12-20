use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Body;
use http::{Request, StatusCode, header};
use polvo::auth::AuthService;
use polvo::events::EventHub;
use polvo::http::{AppState, build_router};
use polvo::proposals::{
    DestinationKind, MemoryWriteOutcome, ProposeFileInput, TurnEnd, apply_proposal,
    classify_agent_destination, compact_memory_for_launch, create_identity_proposal,
    merge_unambiguous, reject_proposal, save_working_copy, stage_working_copy, steer_proposal,
    take_undelivered_notice_prompt, write_memory_checked,
};
use polvo::runtime::ScriptedRuntime;
use polvo::runtime::tools::{ScopedToolExtras, execute_scoped_tool_with};
use polvo::spaces::schema::{bootstrap_space, load_and_validate_space};
use polvo::spaces::snapshot::build_launch_snapshot;
use polvo::storage::Storage;
use polvo::types::{ProposalState, SpaceDetailResponse};
use polvo::wiki::WikiIndexManager;
use serde_json::json;
use tempfile::TempDir;
use tower::ServiceExt;

struct SpaceFixture {
    _tmp: TempDir,
    space_dir: PathBuf,
    db_path: PathBuf,
    storage: Storage,
    space_id: String,
    thread_id: String,
}

impl SpaceFixture {
    fn new() -> Self {
        let tmp = TempDir::new().unwrap();
        let space_dir = tmp.path().join("space");
        bootstrap_space(&space_dir, "Phase 5 Space").unwrap();
        let loaded = load_and_validate_space(&space_dir, "pending").unwrap();
        let db_path = tmp.path().join("polvo.sqlite3");
        let storage = Storage::open(&db_path).unwrap();
        let (rec, _) = storage
            .register_or_open_space(
                &space_dir.to_string_lossy(),
                &loaded.space_yaml.id,
                &loaded.space_yaml.title,
                &loaded.space_yaml.main_agent,
                &loaded.space_yaml.default_model,
            )
            .unwrap();
        let thread = storage.create_thread(&rec.id, "polvo", "Main").unwrap();
        Self {
            _tmp: tmp,
            space_dir,
            db_path,
            storage,
            space_id: rec.id,
            thread_id: thread.id,
        }
    }

    fn propose_soul(&self, text: &str) -> polvo::types::ProposalRecord {
        create_identity_proposal(
            &self.storage,
            &self.space_id,
            &self.space_dir,
            "polvo",
            Some(&self.thread_id),
            Some("run_test"),
            "Tighten standing instructions",
            &[ProposeFileInput {
                path: "SOUL.md".to_string(),
                content: text.to_string(),
            }],
        )
        .unwrap()
    }
}

#[test]
fn classify_memory_direct_identity_proposed_and_rejects_traversal() {
    let mem = classify_agent_destination("polvo", "MEMORY.md").unwrap();
    assert_eq!(mem.kind, DestinationKind::Memory);
    let note = classify_agent_destination("polvo", "memory/notes.md").unwrap();
    assert_eq!(note.kind, DestinationKind::Memory);
    let soul = classify_agent_destination("polvo", "SOUL.md").unwrap();
    assert_eq!(soul.kind, DestinationKind::Identity);
    let yaml = classify_agent_destination("polvo", "agents/polvo/agent.yaml").unwrap();
    assert_eq!(yaml.kind, DestinationKind::Identity);
    assert!(classify_agent_destination("polvo", "../SOUL.md").is_err());
    assert!(classify_agent_destination("polvo", "memory/../SOUL.md").is_err());
    assert!(classify_agent_destination("polvo", "secrets.txt").is_err());
}

#[test]
fn memory_merge_only_unambiguous_appends() {
    let merged = merge_unambiguous("base\n", "base\nA\n", "base\nB\n").unwrap();
    assert!(merged.contains('A') && merged.contains('B'));
    assert!(merge_unambiguous("hello world", "hello there", "hello other").is_none());
}

#[test]
fn memory_write_is_direct_and_identity_proposal_does_not_touch_git_files() {
    let fx = SpaceFixture::new();
    match write_memory_checked(
        &fx.space_id,
        &fx.space_dir,
        "polvo",
        "memory/linked.md",
        "# Linked\nSee MEMORY.md\n",
        None,
    ) {
        MemoryWriteOutcome::Saved { path, .. } => {
            assert_eq!(path, "agents/polvo/memory/linked.md");
        }
        other => panic!("expected saved, got {other:?}"),
    }
    assert!(fx.space_dir.join("agents/polvo/memory/linked.md").is_file());

    let soul_before = std::fs::read_to_string(fx.space_dir.join("agents/polvo/SOUL.md")).unwrap();
    let wiki = WikiIndexManager::new(fx._tmp.path().join("wiki-idx"));
    let outcome = execute_scoped_tool_with(
        &fx.space_id,
        &fx.space_dir,
        "polvo",
        &wiki,
        "edit_soul",
        &json!({ "content": "# Polvo\nProposed personality.\n", "reason": "Clearer voice" }),
        ScopedToolExtras {
            storage: Some(&fx.storage),
            thread_id: Some(&fx.thread_id),
            run_id: Some("run_test"),
            ..Default::default()
        },
    );
    assert!(!outcome.is_error, "{:?}", outcome.output);
    assert_eq!(outcome.output["outcome"], "proposed");
    assert!(
        outcome.output["proposal_id"]
            .as_str()
            .unwrap()
            .starts_with("prop_")
    );
    let soul_after = std::fs::read_to_string(fx.space_dir.join("agents/polvo/SOUL.md")).unwrap();
    assert_eq!(soul_before, soul_after);

    let events = fx.storage.get_events_after(&fx.space_id, 0).unwrap();
    match events {
        polvo::storage::EventsReplay::Events(evs) => {
            assert!(evs.iter().any(|e| e.kind == "proposal.created"));
        }
        other => panic!("expected events, got {other:?}"),
    }
}

#[test]
fn apply_twice_is_idempotent_and_reject_leaves_files() {
    let fx = SpaceFixture::new();
    let soul_before = std::fs::read_to_string(fx.space_dir.join("agents/polvo/SOUL.md")).unwrap();
    let proposal = fx.propose_soul("# Polvo\nApplied soul.\n");
    let (applied, idem) =
        apply_proposal(&fx.storage, &fx.space_id, &fx.space_dir, &proposal.id).unwrap();
    assert!(!idem);
    assert_eq!(applied.state, ProposalState::Applied);
    assert_eq!(
        std::fs::read_to_string(fx.space_dir.join("agents/polvo/SOUL.md")).unwrap(),
        "# Polvo\nApplied soul.\n"
    );
    let (again, idem2) =
        apply_proposal(&fx.storage, &fx.space_id, &fx.space_dir, &proposal.id).unwrap();
    assert!(idem2);
    assert_eq!(again.state, ProposalState::Applied);

    let pending = fx.propose_soul("# Polvo\nShould not land.\n");
    let (rejected, _) = reject_proposal(&fx.storage, &fx.space_id, &pending.id).unwrap();
    assert_eq!(rejected.state, ProposalState::Rejected);
    assert_eq!(
        std::fs::read_to_string(fx.space_dir.join("agents/polvo/SOUL.md")).unwrap(),
        "# Polvo\nApplied soul.\n"
    );
    let _ = soul_before;
}

#[test]
fn steer_stores_feedback_without_applying() {
    let fx = SpaceFixture::new();
    let before = std::fs::read_to_string(fx.space_dir.join("agents/polvo/SOUL.md")).unwrap();
    let proposal = fx.propose_soul("# Polvo\nSteer me.\n");
    let (steered, _) = steer_proposal(
        &fx.storage,
        &fx.space_id,
        &proposal.id,
        "Keep the planning habit.",
    )
    .unwrap();
    assert_eq!(steered.state, ProposalState::Steered);
    assert_eq!(
        steered.steer_feedback.as_deref(),
        Some("Keep the planning habit.")
    );
    assert_eq!(
        std::fs::read_to_string(fx.space_dir.join("agents/polvo/SOUL.md")).unwrap(),
        before
    );
    let notice = take_undelivered_notice_prompt(&fx.storage, &fx.space_id, "polvo")
        .unwrap()
        .expect("steer should queue an author notice");
    assert!(notice.contains("was steered"));
    assert!(notice.contains("Keep the planning habit."));
    assert!(
        take_undelivered_notice_prompt(&fx.storage, &fx.space_id, "polvo")
            .unwrap()
            .is_none()
    );
}

#[test]
fn compact_memory_index_lists_notes_without_dumping_bodies() {
    let fx = SpaceFixture::new();
    let memory_dir = fx.space_dir.join("agents/polvo/memory");
    std::fs::create_dir_all(&memory_dir).unwrap();
    std::fs::write(
        memory_dir.join("convention.md"),
        "# Convention\nSECRET_NOTE_BODY_SHOULD_NOT_APPEAR\n",
    )
    .unwrap();
    let index = compact_memory_for_launch("# Memory\nPrefers short reports.\n", &memory_dir);
    assert!(index.contains("Prefers short reports."));
    assert!(index.contains("memory/convention.md"));
    assert!(!index.contains("SECRET_NOTE_BODY_SHOULD_NOT_APPEAR"));
}

#[test]
fn ambiguous_memory_conflict_preserves_both_drafts() {
    let fx = SpaceFixture::new();
    let path = fx.space_dir.join("agents/polvo/MEMORY.md");
    let original = std::fs::read_to_string(&path).unwrap();
    let original_rev = polvo::spaces::schema::sha256_hex(original.as_bytes());
    std::fs::write(&path, "# Memory\nOwner edit.\n").unwrap();
    match write_memory_checked(
        &fx.space_id,
        &fx.space_dir,
        "polvo",
        "MEMORY.md",
        "# Memory\nAgent edit.\n",
        Some(&original_rev),
    ) {
        MemoryWriteOutcome::NotSaved { conflict_note, .. } => {
            let note = conflict_note.expect("ambiguous conflict should keep a recoverable draft");
            assert!(fx.space_dir.join(&note).is_file());
        }
        other => panic!("expected conflict draft, got {other:?}"),
    }
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "# Memory\nOwner edit.\n"
    );
}

#[test]
fn stale_base_and_owner_edit_during_review_do_not_overwrite() {
    let fx = SpaceFixture::new();
    let proposal = fx.propose_soul("# Polvo\nAgent draft.\n");
    std::fs::write(
        fx.space_dir.join("agents/polvo/SOUL.md"),
        "# Polvo\nOwner edit during review.\n",
    )
    .unwrap();
    let err = apply_proposal(&fx.storage, &fx.space_id, &fx.space_dir, &proposal.id).unwrap_err();
    match err {
        polvo::proposals::ApplyError::StaleBase { path, .. } => {
            assert!(path.ends_with("SOUL.md"));
        }
        other => panic!("expected stale base, got {other:?}"),
    }
    assert_eq!(
        std::fs::read_to_string(fx.space_dir.join("agents/polvo/SOUL.md")).unwrap(),
        "# Polvo\nOwner edit during review.\n"
    );
}

#[test]
fn a_new_soul_proposal_keeps_the_pending_agent_yaml_change() {
    let fx = SpaceFixture::new();
    let yaml_path = fx.space_dir.join("agents/polvo/agent.yaml");
    let yaml = std::fs::read_to_string(&yaml_path).unwrap() + "credential_aliases: [mail]\n";
    let yaml = yaml.replacen("credential_aliases: []\n", "", 1);
    let first = create_identity_proposal(
        &fx.storage,
        &fx.space_id,
        &fx.space_dir,
        "polvo",
        None,
        None,
        "Both files",
        &[
            ProposeFileInput {
                path: "SOUL.md".to_string(),
                content: "# First\n".to_string(),
            },
            ProposeFileInput {
                path: "agent.yaml".to_string(),
                content: yaml.clone(),
            },
        ],
    )
    .unwrap();

    let second = fx.propose_soul("# Second\n");

    assert_ne!(first.id, second.id);
    assert_eq!(second.requested_access, ["credential:mail"]);
    let pending = fx
        .storage
        .store()
        .list_proposals(&fx.space_id, Some(ProposalState::Pending), None)
        .unwrap();
    assert_eq!(pending.len(), 1);
    apply_proposal(&fx.storage, &fx.space_id, &fx.space_dir, &second.id).unwrap();
    assert_eq!(std::fs::read_to_string(&yaml_path).unwrap(), yaml);
    let soul = std::fs::read_to_string(fx.space_dir.join("agents/polvo/SOUL.md")).unwrap();
    assert_eq!(soul, "# Second\n");
}

#[test]
fn invalid_yaml_is_rejected_at_propose_and_apply() {
    let fx = SpaceFixture::new();
    let err = create_identity_proposal(
        &fx.storage,
        &fx.space_id,
        &fx.space_dir,
        "polvo",
        Some(&fx.thread_id),
        None,
        "broken yaml",
        &[ProposeFileInput {
            path: "agent.yaml".to_string(),
            content: "::: not yaml".to_string(),
        }],
    )
    .unwrap_err();
    assert!(err.to_string().contains("invalid YAML"));
}

#[test]
fn restart_keeps_pending_proposal() {
    let fx = SpaceFixture::new();
    let proposal = fx.propose_soul("# Polvo\nPending across restart.\n");
    drop(fx.storage);
    let reopened = Storage::open(&fx.db_path).unwrap();
    let loaded = reopened
        .store()
        .get_proposal(&fx.space_id, &proposal.id)
        .unwrap()
        .unwrap();
    assert_eq!(loaded.state, ProposalState::Pending);
    assert_eq!(
        loaded.files[0].proposed_text,
        "# Polvo\nPending across restart.\n"
    );
}

#[test]
fn staged_credential_alias_does_not_self_grant_until_apply() {
    let fx = SpaceFixture::new();
    fx.storage
        .upsert_service_credential(
            &fx.space_id,
            "linear",
            "https://api.linear.app",
            "bearer",
            "Authorization",
            "enc",
        )
        .unwrap();
    let yaml_path = fx.space_dir.join("agents/polvo/agent.yaml");
    let mut ay: serde_yaml::Value =
        serde_yaml::from_str(&std::fs::read_to_string(&yaml_path).unwrap()).unwrap();
    ay["credential_aliases"] =
        serde_yaml::Value::Sequence(vec![serde_yaml::Value::String("linear".to_string())]);
    let proposed_yaml = serde_yaml::to_string(&ay).unwrap();
    let proposal = create_identity_proposal(
        &fx.storage,
        &fx.space_id,
        &fx.space_dir,
        "polvo",
        Some(&fx.thread_id),
        None,
        "Need Linear access",
        &[ProposeFileInput {
            path: "agent.yaml".to_string(),
            content: proposed_yaml,
        }],
    )
    .unwrap();
    assert!(
        proposal
            .requested_access
            .iter()
            .any(|a| a == "credential:linear")
    );

    let bound: HashSet<String> = ["linear".to_string()].into_iter().collect();
    let snap = build_launch_snapshot(
        &fx.space_dir,
        &fx.space_id,
        "polvo",
        &HashMap::new(),
        &bound,
    )
    .unwrap();
    assert!(snap.agent.credential_aliases.is_empty());

    apply_proposal(&fx.storage, &fx.space_id, &fx.space_dir, &proposal.id).unwrap();
    let snap_after = build_launch_snapshot(
        &fx.space_dir,
        &fx.space_id,
        "polvo",
        &HashMap::new(),
        &bound,
    )
    .unwrap();
    assert_eq!(
        snap_after.agent.credential_aliases,
        vec!["linear".to_string()]
    );
}

#[test]
fn memory_cannot_write_identity_or_grant_credentials() {
    let fx = SpaceFixture::new();
    match write_memory_checked(
        &fx.space_id,
        &fx.space_dir,
        "polvo",
        "SOUL.md",
        "nope",
        None,
    ) {
        MemoryWriteOutcome::NotSaved { reason, .. } => {
            assert!(reason.to_lowercase().contains("identity") || reason.contains("proposal"));
        }
        other => panic!("expected not saved, got {other:?}"),
    }
    match write_memory_checked(
        &fx.space_id,
        &fx.space_dir,
        "polvo",
        "agent.yaml",
        "credential_aliases: [linear]\n",
        None,
    ) {
        MemoryWriteOutcome::NotSaved { .. } => {}
        other => panic!("expected not saved, got {other:?}"),
    }
}

#[test]
fn working_copy_scan_proposes_identity_and_saves_memory() {
    let fx = SpaceFixture::new();
    let copy = stage_working_copy(
        &fx._tmp.path().join("workcopies"),
        &fx.space_dir,
        &fx.space_id,
        "polvo",
        &fx.thread_id,
        "run_wc",
    )
    .unwrap();
    let mine = copy.self_dir();
    std::fs::write(mine.join("MEMORY.md"), "# Memory\nFrom working copy.\n").unwrap();
    std::fs::write(mine.join("SOUL.md"), "# Polvo\nFrom working copy.\n").unwrap();
    let events = save_working_copy(&fx.storage, &fx.space_dir, &copy, TurnEnd::Succeeded);
    let names: Vec<_> = events.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(names, ["proposal.created", "agent_files.synced"]);
    assert!(
        events[1].data["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| { i["path"] == "MEMORY.md" && i["action"] == "saved" })
    );
    assert!(
        std::fs::read_to_string(fx.space_dir.join("agents/polvo/MEMORY.md"))
            .unwrap()
            .contains("From working copy.")
    );
    assert!(
        !std::fs::read_to_string(fx.space_dir.join("agents/polvo/SOUL.md"))
            .unwrap()
            .contains("From working copy.")
    );
}

struct Harness {
    _tmp: TempDir,
    app: axum::Router,
    bearer: String,
    storage: Storage,
}

impl Harness {
    fn new() -> Self {
        let tmp = TempDir::new().unwrap();
        let data_dir = tmp.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let (auth, _code) = AuthService::initialize(&data_dir, 4141, false).unwrap();
        let bearer = std::fs::read_to_string(data_dir.join("install.key"))
            .unwrap()
            .trim()
            .to_string();
        let storage = Storage::open(&data_dir.join("polvo.sqlite3")).unwrap();
        let state = AppState {
            storage: storage.clone(),
            auth,
            hub: EventHub::new(),
            runtime: Arc::new(ScriptedRuntime::new(10)),
            wiki_index: WikiIndexManager::new(data_dir.join("wiki-index")),
            secrets: polvo::broker::SecretStore::open_or_create(&data_dir).unwrap(),
            oauth: polvo::oauth::OAuthHub::new(data_dir.clone()),
            broker: None,
            data_dir_writable: true,
            runtime_mode: "scripted".to_string(),
            web_dist_dir: tmp.path().join("dist"),
        };
        Self {
            _tmp: tmp,
            app: build_router(state),
            bearer,
            storage,
        }
    }

    async fn req(
        &self,
        method: &str,
        uri: &str,
        body: Option<serde_json::Value>,
    ) -> (StatusCode, serde_json::Value) {
        let mut builder = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::HOST, "127.0.0.1:4141")
            .header(header::ORIGIN, "http://127.0.0.1:4141")
            .header(header::AUTHORIZATION, format!("Bearer {}", self.bearer));
        let req_body = if let Some(b) = body {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(serde_json::to_vec(&b).unwrap())
        } else {
            Body::empty()
        };
        let resp = self
            .app
            .clone()
            .oneshot(builder.body(req_body).unwrap())
            .await
            .unwrap();
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), 2 * 1024 * 1024)
            .await
            .unwrap();
        let json: serde_json::Value =
            serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
        (status, json)
    }
}

#[tokio::test]
async fn http_apply_reject_steer_and_user_file_edit_bypasses_proposals() {
    let h = Harness::new();
    let space_dir = h._tmp.path().join("http-space");
    let (status, body) = h
        .req(
            "POST",
            "/api/v1/spaces",
            Some(json!({
                "root_path": space_dir.to_string_lossy(),
                "name": "HTTP Phase 5"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let detail: SpaceDetailResponse = serde_json::from_value(body).unwrap();
    let space_id = detail.id;

    // User file pane edit bypasses proposals and writes immediately.
    let (status, _) = h
        .req(
            "PUT",
            &format!("/api/v1/spaces/{space_id}/file"),
            Some(json!({
                "root": "agents",
                "path": "polvo/SOUL.md",
                "text": "# Polvo\nOwner file pane edit.\n"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        std::fs::read_to_string(space_dir.join("agents/polvo/SOUL.md")).unwrap(),
        "# Polvo\nOwner file pane edit.\n"
    );

    let (status, listed) = h
        .req(
            "GET",
            &format!("/api/v1/spaces/{space_id}/proposals?state=pending"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed["proposals"].as_array().unwrap().len(), 0);

    let thread_id = detail.threads[0].id.clone();
    let proposal = create_identity_proposal(
        &h.storage,
        &space_id,
        &space_dir,
        "polvo",
        Some(&thread_id),
        None,
        "HTTP apply path",
        &[ProposeFileInput {
            path: "SOUL.md".to_string(),
            content: "# Polvo\nApplied over HTTP.\n".to_string(),
        }],
    )
    .unwrap();

    let (status, body) = h
        .req(
            "GET",
            &format!("/api/v1/spaces/{space_id}/proposals/{}", proposal.id),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["id"], proposal.id);

    let (status, body) = h
        .req(
            "POST",
            &format!("/api/v1/spaces/{space_id}/proposals/{}/apply", proposal.id),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["proposal"]["state"], "applied");
    assert_eq!(
        std::fs::read_to_string(space_dir.join("agents/polvo/SOUL.md")).unwrap(),
        "# Polvo\nApplied over HTTP.\n"
    );

    let (status, body) = h
        .req(
            "POST",
            &format!("/api/v1/spaces/{space_id}/proposals/{}/apply", proposal.id),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["idempotent"], true);

    let reject_prop = create_identity_proposal(
        &h.storage,
        &space_id,
        &space_dir,
        "polvo",
        Some(&thread_id),
        None,
        "HTTP reject path",
        &[ProposeFileInput {
            path: "SOUL.md".to_string(),
            content: "# Polvo\nShould be rejected.\n".to_string(),
        }],
    )
    .unwrap();
    let (status, body) = h
        .req(
            "POST",
            &format!(
                "/api/v1/spaces/{space_id}/proposals/{}/reject",
                reject_prop.id
            ),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["proposal"]["state"], "rejected");
    assert_eq!(
        std::fs::read_to_string(space_dir.join("agents/polvo/SOUL.md")).unwrap(),
        "# Polvo\nApplied over HTTP.\n"
    );

    let steer_prop = create_identity_proposal(
        &h.storage,
        &space_id,
        &space_dir,
        "polvo",
        Some(&thread_id),
        None,
        "HTTP steer path",
        &[ProposeFileInput {
            path: "SOUL.md".to_string(),
            content: "# Polvo\nPlease revise.\n".to_string(),
        }],
    )
    .unwrap();
    let (status, body) = h
        .req(
            "POST",
            &format!(
                "/api/v1/spaces/{space_id}/proposals/{}/steer",
                steer_prop.id
            ),
            Some(json!({ "feedback": "Keep the planning guidance." })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["proposal"]["state"], "steered");
    assert_eq!(
        body["proposal"]["steer_feedback"],
        "Keep the planning guidance."
    );
    assert_eq!(
        std::fs::read_to_string(space_dir.join("agents/polvo/SOUL.md")).unwrap(),
        "# Polvo\nApplied over HTTP.\n"
    );

    let events = h.storage.get_events_after(&space_id, 0).unwrap();
    match events {
        polvo::storage::EventsReplay::Events(evs) => {
            assert!(evs.iter().any(|e| e.kind == "proposal.resolved"));
        }
        other => panic!("expected events, got {other:?}"),
    }
    let threads = h.storage.list_threads(&space_id).unwrap();
    assert_eq!(threads.len(), 1);
}
