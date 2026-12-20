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
use polvo::types::SpaceDetailResponse;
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

async fn create_space(h: &Harness, path: &std::path::Path, name: &str) -> SpaceDetailResponse {
    let (status, body) = h
        .req(
            "POST",
            "/api/v1/spaces",
            Some(serde_json::json!({
                "root_path": path.to_string_lossy(),
                "name": name
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    serde_json::from_value(body).unwrap()
}

#[tokio::test]
async fn sharing_links_identity_without_copying_grants_or_inferring_clones() {
    let h = Harness::new();
    let tmp = TempDir::new().unwrap();
    let one = create_space(&h, &tmp.path().join("one"), "One").await;
    let two = create_space(&h, &tmp.path().join("two"), "Two").await;

    let (status, created) = h
        .req(
            "POST",
            &format!("/api/v1/spaces/{}/agents", one.id),
            Some(serde_json::json!({
                "name": "Ada",
                "role": "Researcher",
                "soul": "# Ada\nStay curious.\n"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let ada_id = created["id"].as_str().unwrap().to_string();

    let (status, shared) = h
        .req(
            "PATCH",
            &format!("/api/v1/spaces/{}/agents/{ada_id}", one.id),
            Some(serde_json::json!({
                "name": "Ada",
                "space_ids": [one.id, two.id]
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{shared}");
    assert!(shared["profile_id"].as_str().is_some());

    let (status, dest) = h
        .req("GET", &format!("/api/v1/spaces/{}", two.id), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let dest: SpaceDetailResponse = serde_json::from_value(dest).unwrap();
    let linked = dest
        .agents
        .iter()
        .find(|agent| agent.profile_id == shared["profile_id"].as_str().map(str::to_string))
        .expect("shared agent");
    assert_eq!(linked.name, "Ada");
    assert!(linked.skills.is_empty());
    assert!(linked.projects.is_empty());
    assert!(linked.credential_aliases.is_empty());
    assert!(linked.use_default_model);
    assert_ne!(linked.id, "polvo");

    let (status, renamed) = h
        .req(
            "PATCH",
            &format!("/api/v1/spaces/{}/agents/{ada_id}", one.id),
            Some(serde_json::json!({ "name": "Ada Lovelace" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{renamed}");
    let (status, dest) = h
        .req("GET", &format!("/api/v1/spaces/{}", two.id), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let dest: SpaceDetailResponse = serde_json::from_value(dest).unwrap();
    assert!(dest.agents.iter().any(|agent| agent.name == "Ada Lovelace"));

    let clone_dir = tmp.path().join("clone");
    copy_dir(&tmp.path().join("one"), &clone_dir);
    let cloned = create_space(&h, &clone_dir, "Clone").await;
    assert!(cloned.is_clone);
    let cloned_ada = cloned
        .agents
        .iter()
        .find(|agent| agent.id == ada_id)
        .unwrap();
    assert!(cloned_ada.profile_id.is_none());
}

#[tokio::test]
async fn cannot_unshare_a_main_agent() {
    let h = Harness::new();
    let tmp = TempDir::new().unwrap();
    let one = create_space(&h, &tmp.path().join("one"), "One").await;
    let two = create_space(&h, &tmp.path().join("two"), "Two").await;
    let (status, body) = h
        .req(
            "PATCH",
            &format!("/api/v1/spaces/{}/agents/polvo", one.id),
            Some(serde_json::json!({ "space_ids": [two.id] })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &dest);
        } else {
            std::fs::copy(entry.path(), dest).unwrap();
        }
    }
}
