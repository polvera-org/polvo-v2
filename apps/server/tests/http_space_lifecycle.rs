use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Body;
use http::{Request, StatusCode, header};
use polvo::auth::AuthService;
use polvo::events::EventHub;
use polvo::http::{AppState, build_router};
use polvo::plans::TURN_HOOKS;
use polvo::runtime::ScriptedRuntime;
use polvo::spaces::git::git_run;
use polvo::storage::Storage;
use polvo::turns::Turns;
use polvo::types::{
    FileReadResponse, GitHistoryResponse, RevisionConflictEnvelope, SpaceDetailResponse,
    WikiLinksResponse, WikiSearchResponse,
};
use polvo::wiki::WikiIndexManager;
use tempfile::TempDir;
use tower::ServiceExt;

struct Harness {
    _tmp: TempDir,
    app: axum::Router,
    bearer: String,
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
        let hub = EventHub::new();
        let wiki_index = WikiIndexManager::new(data_dir.join("wiki-index"));
        let secrets = polvo::broker::SecretStore::open_or_create(&data_dir).unwrap();
        let turns = Turns::new(
            storage.clone(),
            hub.clone(),
            Arc::new(ScriptedRuntime::new(10)),
            TURN_HOOKS,
        );
        let state = AppState {
            storage,
            auth,
            hub,
            turns,
            wiki_index,
            secrets,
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

#[test]
fn space_contract_fixtures_deserialize() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../contracts/v1/examples");
    let _: FileReadResponse =
        serde_json::from_str(&std::fs::read_to_string(root.join("file.read.json")).unwrap())
            .unwrap();
    let _: RevisionConflictEnvelope = serde_json::from_str(
        &std::fs::read_to_string(root.join("error.revision_conflict.json")).unwrap(),
    )
    .unwrap();
    let _: WikiSearchResponse =
        serde_json::from_str(&std::fs::read_to_string(root.join("wiki.search.json")).unwrap())
            .unwrap();
}

#[tokio::test]
async fn reopen_move_clone_external_edit_conflict_and_wiki() {
    let h = Harness::new();
    let tmp = TempDir::new().unwrap();
    let space1_dir = tmp.path().join("space-one");
    let proj_dir = tmp.path().join("ordinary-proj");
    std::fs::create_dir_all(&proj_dir).unwrap();
    std::fs::write(proj_dir.join("notes.md"), "# Project Notes\n").unwrap();

    // 1. Create Git space via HTTP
    let (status, body) = h
        .req(
            "POST",
            "/api/v1/spaces",
            Some(serde_json::json!({
                "root_path": space1_dir.to_string_lossy(),
                "name": "Space One"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let detail: SpaceDetailResponse = serde_json::from_value(body).unwrap();
    assert!(!detail.is_clone);
    assert_eq!(detail.main_agent_id, "polvo");
    assert_eq!(detail.agents.len(), 1);
    let space1_id = detail.id.clone();

    // 2. Attach ordinary project folder
    let (status, body) = h
        .req(
            "POST",
            &format!("/api/v1/spaces/{space1_id}/projects"),
            Some(serde_json::json!({
                "local_path": proj_dir.to_string_lossy(),
                "alias": "notes"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let with_proj: SpaceDetailResponse = serde_json::from_value(body).unwrap();
    assert_eq!(with_proj.projects.len(), 1);
    assert!(with_proj.projects[0].bound);

    // 3. External edit to SOUL.md -> Settings (GET space) and Files (GET file) agree
    std::fs::write(
        space1_dir.join("agents/polvo/SOUL.md"),
        "# Polvo\nExternal agreement check.\n",
    )
    .unwrap();
    let (status, body) = h
        .req("GET", &format!("/api/v1/spaces/{space1_id}"), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let settings_view: SpaceDetailResponse = serde_json::from_value(body).unwrap();
    let (status, body) = h
        .req(
            "GET",
            &format!("/api/v1/spaces/{space1_id}/file?root=agents&path=polvo/SOUL.md"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let file_view: FileReadResponse = serde_json::from_value(body).unwrap();
    assert_eq!(
        settings_view.agents[0].soul,
        file_view.text.clone().unwrap()
    );

    // 4. Stale save returns 409 revision_conflict with current_revision & current_text without clobbering
    let (status, body) = h
        .req(
            "PUT",
            &format!("/api/v1/spaces/{space1_id}/file"),
            Some(serde_json::json!({
                "root": "agents",
                "path": "polvo/SOUL.md",
                "text": "# My Conflicting Draft\n",
                "expected_revision": "stale_rev_000"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let conflict: RevisionConflictEnvelope = serde_json::from_value(body).unwrap();
    assert_eq!(conflict.error.code, "revision_conflict");
    assert_eq!(conflict.current_revision, file_view.revision);
    assert_eq!(
        conflict.current_text.as_deref(),
        Some("# Polvo\nExternal agreement check.\n")
    );

    // 5. Wiki create + backlinks + search over HTTP
    let (status, _) = h
        .req(
            "POST",
            &format!("/api/v1/spaces/{space1_id}/file"),
            Some(serde_json::json!({
                "root": "wiki",
                "path": "architecture.md",
                "text": "# Architecture\n\n## Storage\n\nSee [[index]] for overview. UniqueToken9941.\n"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = h
        .req(
            "GET",
            &format!("/api/v1/spaces/{space1_id}/wiki/search?q=UniqueToken9941"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let search: WikiSearchResponse = serde_json::from_value(body).unwrap();
    assert_eq!(search.hits.len(), 1);
    assert_eq!(search.hits[0].path, "wiki/architecture.md");

    let (status, body) = h
        .req(
            "GET",
            &format!("/api/v1/spaces/{space1_id}/wiki/links?path=index.md"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let links: WikiLinksResponse = serde_json::from_value(body).unwrap();
    assert!(
        links
            .backlinks
            .iter()
            .any(|l| l.source_path == "wiki/architecture.md")
    );

    // 6. History endpoint works
    let (status, body) = h
        .req("GET", &format!("/api/v1/spaces/{space1_id}/history"), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let hist: GitHistoryResponse = serde_json::from_value(body).unwrap();
    assert!(!hist.commits.is_empty());

    // 7. Clone the Git space -> new local space_id, is_clone=true, ZERO inherited project bindings!
    let clone_dir = tmp.path().join("space-clone");
    git_run(
        tmp.path(),
        &[
            "clone",
            &space1_dir.to_string_lossy(),
            &clone_dir.to_string_lossy(),
        ],
    )
    .unwrap();
    let (status, body) = h
        .req(
            "POST",
            "/api/v1/spaces",
            Some(serde_json::json!({
                "root_path": clone_dir.to_string_lossy()
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let cloned: SpaceDetailResponse = serde_json::from_value(body).unwrap();
    assert!(cloned.is_clone);
    assert_ne!(cloned.id, space1_id);
    assert_eq!(cloned.portable_id, detail.portable_id);
    assert_eq!(cloned.projects.len(), 1);
    assert!(!cloned.projects[0].bound); // Zero inherited local bindings!
    assert!(!cloned.missing_bindings.is_empty());

    // 8. Move space1_dir -> same local space_id preserved!
    let moved_dir = tmp.path().join("space-one-moved");
    std::fs::rename(&space1_dir, &moved_dir).unwrap();
    let (status, body) = h
        .req(
            "POST",
            "/api/v1/spaces",
            Some(serde_json::json!({
                "root_path": moved_dir.to_string_lossy()
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let moved: SpaceDetailResponse = serde_json::from_value(body).unwrap();
    assert_eq!(moved.id, space1_id);
    assert!(!moved.is_clone);
    assert!(moved.projects[0].bound);
}
