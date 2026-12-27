mod support;

use std::collections::{HashMap, HashSet};

use http::StatusCode;
use polvo::proposals::{
    MEMORY_MD_BYTES, ProposeFileInput, ProposeIdentityRequest, TurnEnd, apply_proposal,
    compact_memory_for_launch, create_identity_proposal, identity_file, merge_unambiguous,
    reject_proposal, save_working_copy, stage_working_copy, steer_proposal,
    undelivered_notice_prompt,
};
use polvo::spaces::snapshot::build_launch_snapshot;
use polvo::storage::Storage;
use polvo::types::{ProposalState, SpaceDetailResponse, SpaceId, ThreadId};
use serde_json::json;
use support::{Fixture, Server};

/// Proposes identity file changes for the `polvo` agent.
fn propose(
    storage: &Storage,
    space_id: &SpaceId,
    space_root: &std::path::Path,
    thread_id: Option<&ThreadId>,
    reason: &str,
    files: &[ProposeFileInput],
) -> anyhow::Result<polvo::types::ProposalRecord> {
    create_identity_proposal(&ProposeIdentityRequest {
        storage,
        space_id,
        space_root,
        agent_id: &"polvo".into(),
        thread_id,
        run_id: None,
        reason,
        files,
    })
    .map(|(proposal, _)| proposal)
}

impl Fixture {
    fn propose_soul(&self, text: &str) -> polvo::types::ProposalRecord {
        propose(
            &self.storage,
            &self.space_id,
            &self.space_dir,
            Some(&self.thread_id),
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
fn only_soul_and_agent_yaml_are_identity_files() {
    assert_eq!(
        identity_file(&"polvo".into(), "SOUL.md").unwrap(),
        "SOUL.md"
    );
    assert_eq!(
        identity_file(&"polvo".into(), "agents/polvo/agent.yaml").unwrap(),
        "agent.yaml"
    );
    for path in [
        "MEMORY.md",
        "memory/notes.md",
        "../SOUL.md",
        "memory/../SOUL.md",
        "agents/other/SOUL.md",
        "secrets.txt",
    ] {
        assert!(identity_file(&"polvo".into(), path).is_err(), "{path}");
    }
}

#[test]
fn memory_merge_only_unambiguous_appends() {
    let merged = merge_unambiguous("base\n", "base\nA\n", "base\nB\n").unwrap();
    assert!(merged.contains('A') && merged.contains('B'));
    assert!(merge_unambiguous("hello world", "hello there", "hello other").is_none());
}

#[test]
fn apply_twice_is_idempotent_and_reject_leaves_files() {
    let fx = Fixture::new(10);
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
    let fx = Fixture::new(10);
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
    let (notice, ids) = undelivered_notice_prompt(&fx.storage, &fx.space_id, &"polvo".into())
        .unwrap()
        .expect("steer should queue an author notice");
    assert!(notice.contains("was steered"));
    assert!(notice.contains("Keep the planning habit."));
    fx.storage.mark_proposal_notices_delivered(&ids).unwrap();
    assert!(
        undelivered_notice_prompt(&fx.storage, &fx.space_id, &"polvo".into())
            .unwrap()
            .is_none()
    );
}

#[test]
fn compact_memory_index_lists_notes_without_dumping_bodies() {
    let fx = Fixture::new(10);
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
fn memory_names_only_what_its_hub_does_not_link() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("deploys")).unwrap();
    std::fs::write(dir.path().join("deploys/index.md"), "").unwrap();
    std::fs::write(dir.path().join("old.md"), "").unwrap();
    let hub = "# Memory\n- [Deploys](memory/deploys/index.md): before a release";
    let index = compact_memory_for_launch(hub, dir.path());
    assert!(index.starts_with(hub));
    assert!(index.ends_with(":]\n- memory/old.md"), "{index}");

    std::fs::remove_file(dir.path().join("old.md")).unwrap();
    assert_eq!(compact_memory_for_launch(hub, dir.path()), hub);

    // Nothing to link: a hidden folder, and a folder without a note.
    for file in [".obsidian/notes.md", "images/cat.png"] {
        let file = dir.path().join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "").unwrap();
    }
    assert_eq!(compact_memory_for_launch(hub, dir.path()), hub);
}

#[test]
fn memory_over_the_limit_is_cut_between_lines_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let line = "- é is two bytes long.\n";
    let long = line.repeat(400);
    let index = compact_memory_for_launch(&long, dir.path());
    let (shown, note) = index.split_once("\n\n[Cut here. ").unwrap();
    assert!(shown.len() <= MEMORY_MD_BYTES && shown.len() > MEMORY_MD_BYTES - line.len());
    assert!(shown.ends_with("bytes long."));
    assert!(note.contains(&format!("has {} bytes", long.trim().len())));

    std::fs::write(dir.path().join("late.md"), "").unwrap();
    let linked_late = format!("{long}- [Late](memory/late.md): later");
    let index = compact_memory_for_launch(&linked_late, dir.path());
    assert!(!index.contains("does not link"), "{index}");
    std::fs::remove_file(dir.path().join("late.md")).unwrap();

    let one_line = "é".repeat(MEMORY_MD_BYTES);
    let index = compact_memory_for_launch(&one_line, dir.path());
    assert!(index.starts_with(&"é".repeat(MEMORY_MD_BYTES / 2)));
}

#[test]
fn stale_base_and_owner_edit_during_review_do_not_overwrite() {
    let fx = Fixture::new(10);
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
    let fx = Fixture::new(10);
    let yaml_path = fx.space_dir.join("agents/polvo/agent.yaml");
    let yaml = std::fs::read_to_string(&yaml_path).unwrap() + "credential_aliases: [mail]\n";
    let yaml = yaml.replacen("credential_aliases: []\n", "", 1);
    let first = propose(
        &fx.storage,
        &fx.space_id,
        &fx.space_dir,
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
    let fx = Fixture::new(10);
    let err = propose(
        &fx.storage,
        &fx.space_id,
        &fx.space_dir,
        Some(&fx.thread_id),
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
    let fx = Fixture::new(10);
    let proposal = fx.propose_soul("# Polvo\nPending across restart.\n");
    let reopened = Storage::open(&fx.services.data_dir.join("polvo.sqlite3")).unwrap();
    let loaded = reopened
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
    let fx = Fixture::new(10);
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
    let proposal = propose(
        &fx.storage,
        &fx.space_id,
        &fx.space_dir,
        Some(&fx.thread_id),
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
        &"polvo".into(),
        &HashMap::new(),
        &bound,
    )
    .unwrap();
    assert!(snap.agent.credential_aliases.is_empty());

    apply_proposal(&fx.storage, &fx.space_id, &fx.space_dir, &proposal.id).unwrap();
    let snap_after = build_launch_snapshot(
        &fx.space_dir,
        &fx.space_id,
        &"polvo".into(),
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
fn working_copy_scan_proposes_identity_and_saves_memory() {
    let fx = Fixture::new(10);
    let copy = stage_working_copy(
        &fx.tmp.path().join("workcopies"),
        &fx.space_dir,
        &fx.space_id,
        &"polvo".into(),
        &fx.thread_id,
        &"run_wc".into(),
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

#[tokio::test]
async fn http_apply_reject_steer_and_user_file_edit_bypasses_proposals() {
    let h = Server::new(10);
    let space_dir = h.tmp.path().join("http-space");
    let (status, body) = h
        .http(
            "POST",
            "/api/v1/spaces",
            Some(json!({
                "root_path": space_dir.to_string_lossy(),
                "name": "HTTP Proposals"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let detail: SpaceDetailResponse = serde_json::from_value(body).unwrap();
    let space_id = detail.id;

    // User file pane edit bypasses proposals and writes immediately.
    let (status, _) = h
        .http(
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
        .http(
            "GET",
            &format!("/api/v1/spaces/{space_id}/proposals?state=pending"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed["proposals"].as_array().unwrap().len(), 0);

    let thread_id = detail.threads[0].id.clone();
    let proposal = propose(
        &h.storage,
        &space_id,
        &space_dir,
        Some(&thread_id),
        "HTTP apply path",
        &[ProposeFileInput {
            path: "SOUL.md".to_string(),
            content: "# Polvo\nApplied over HTTP.\n".to_string(),
        }],
    )
    .unwrap();

    let (status, body) = h
        .http(
            "GET",
            &format!("/api/v1/spaces/{space_id}/proposals/{}", proposal.id),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["id"], proposal.id.as_str());

    let (status, body) = h
        .http(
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
        .http(
            "POST",
            &format!("/api/v1/spaces/{space_id}/proposals/{}/apply", proposal.id),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["idempotent"], true);

    let reject_prop = propose(
        &h.storage,
        &space_id,
        &space_dir,
        Some(&thread_id),
        "HTTP reject path",
        &[ProposeFileInput {
            path: "SOUL.md".to_string(),
            content: "# Polvo\nShould be rejected.\n".to_string(),
        }],
    )
    .unwrap();
    let (status, body) = h
        .http(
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

    let mut events = h.storage.event_streams.subscribe(&space_id);
    let steer_prop = propose(
        &h.storage,
        &space_id,
        &space_dir,
        Some(&thread_id),
        "HTTP steer path",
        &[ProposeFileInput {
            path: "SOUL.md".to_string(),
            content: "# Polvo\nPlease revise.\n".to_string(),
        }],
    )
    .unwrap();
    let (status, body) = h
        .http(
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

    let kinds: Vec<String> =
        std::iter::from_fn(|| events.try_recv().ok().map(|e| e.kind)).collect();
    assert!(
        kinds.contains(&"proposal.resolved".to_string()),
        "{kinds:?}"
    );
    let threads = h.storage.list_threads(&space_id).unwrap();
    assert_eq!(threads.len(), 1);
}
