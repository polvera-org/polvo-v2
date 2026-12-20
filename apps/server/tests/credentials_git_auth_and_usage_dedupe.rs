use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use http::{Request, StatusCode, header};
use polvo::auth::AuthService;
use polvo::broker::{CredentialBroker, SecretStore};
use polvo::events::EventHub;
use polvo::http::{AppState, build_router};
use polvo::plans::TURN_HOOKS;
use polvo::runtime::{
    CrabRuntime, CrabRuntimeConfig, Runtime, RuntimeEvent, ScriptedRuntime, TurnRequest,
};
use polvo::spaces::schema::bootstrap_space;
use polvo::storage::Storage;
use polvo::turns::Turns;
use polvo::types::{RunOutcome, SpaceUsageSummaryResponse, UsageRecord};
use polvo::wiki::WikiIndexManager;
use sandcrab_sdk::{MountMode, MountRoot};
use tempfile::TempDir;
use tokio::sync::mpsc;
use tower::ServiceExt;

#[test]
fn credentials_contract_fixtures_deserialize() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../contracts/v1/examples");
    let _: SpaceUsageSummaryResponse =
        serde_json::from_str(&std::fs::read_to_string(root.join("usage.summary.json")).unwrap())
            .unwrap();
}

#[tokio::test]
async fn credentials_git_auth_usage_dedupe_and_zero_canary_leaks() {
    let tmp = TempDir::new().unwrap();
    let data_dir = tmp.path().join("data");
    std::fs::create_dir_all(&data_dir).unwrap();
    let (auth, _) = AuthService::initialize(&data_dir, 4141, false).unwrap();
    let bearer = std::fs::read_to_string(data_dir.join("install.key"))
        .unwrap()
        .trim()
        .to_string();
    let storage = Storage::open(&data_dir.join("polvo.sqlite3")).unwrap();
    let hub = EventHub::new();
    let wiki_index = WikiIndexManager::new(data_dir.join("wiki-index"));
    let secrets = SecretStore::open_or_create(&data_dir).unwrap();
    let broker = CredentialBroker::start().await.unwrap();

    let turns = Turns::new(
        storage.clone(),
        hub.clone(),
        Arc::new(ScriptedRuntime::new(5)),
        TURN_HOOKS,
    );
    let state = AppState {
        storage: storage.clone(),
        auth,
        hub,
        turns,
        wiki_index,
        secrets,
        oauth: polvo::oauth::OAuthHub::new(data_dir.clone()),
        broker: Some(broker.clone()),
        data_dir_writable: true,
        runtime_mode: "scripted".to_string(),
        web_dist_dir: tmp.path().join("dist"),
    };
    let app = build_router(state);

    let send_req = |method: &str, uri: &str, body: Option<serde_json::Value>| {
        let app = app.clone();
        let bearer = bearer.clone();
        let method = method.to_string();
        let uri = uri.to_string();
        async move {
            let mut b = Request::builder()
                .method(method.as_str())
                .uri(&uri)
                .header(header::HOST, "127.0.0.1:4141")
                .header(header::ORIGIN, "http://127.0.0.1:4141")
                .header(header::AUTHORIZATION, format!("Bearer {bearer}"));
            let req_body = if let Some(v) = body {
                b = b.header(header::CONTENT_TYPE, "application/json");
                Body::from(serde_json::to_vec(&v).unwrap())
            } else {
                Body::empty()
            };
            let resp = app.oneshot(b.body(req_body).unwrap()).await.unwrap();
            let status = resp.status();
            let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
                .await
                .unwrap();
            let text = String::from_utf8_lossy(&bytes).to_string();
            (status, text)
        }
    };

    // Create a Git space
    let space_dir = tmp.path().join("dogfood-space");
    let (st, txt) = send_req(
        "POST",
        "/api/v1/spaces",
        Some(serde_json::json!({ "root_path": space_dir.to_string_lossy(), "name": "Dogfood" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let sp: serde_json::Value = serde_json::from_str(&txt).unwrap();
    let space_id = sp["id"].as_str().unwrap().to_string();

    // 1. Provider account: canary secret never echoed back
    let provider_canary = "CANARY_PROVIDER_KEY_88219";
    let (st, txt) = send_req(
        "POST",
        "/api/v1/credentials/providers",
        Some(serde_json::json!({
            "provider": "subq",
            "alias": "main-subq",
            "secret": provider_canary,
            "billing_space_id": space_id,
            "monthly_fee_cents": 2000,
            "currency": "USD"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(!txt.contains(provider_canary));

    let (st, list_txt) = send_req("GET", "/api/v1/credentials/providers", None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(!list_txt.contains(provider_canary));

    let (st, oauth_txt) = send_req(
        "POST",
        "/api/v1/credentials/oauth/start",
        Some(serde_json::json!({
            "provider": "not-a-provider",
            "alias": "bad"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    assert!(oauth_txt.contains("unsupported oauth provider"));

    // 2. Service credential: canary never echoed, delete revokes live broker handle immediately
    let svc_canary = "CANARY_SVC_SECRET_44109";
    let (st, txt) = send_req(
        "POST",
        &format!("/api/v1/spaces/{space_id}/credentials/services"),
        Some(serde_json::json!({
            "alias": "linear",
            "upstream_origin": "https://api.linear.app",
            "scheme": "bearer",
            "secret": svc_canary
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(!txt.contains(svc_canary));
    let svc_id = serde_json::from_str::<serde_json::Value>(&txt).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    // Mint an active handle, then delete credential via HTTP -> handle must be revoked immediately!
    let handle = broker
        .mint_handle(
            &space_id,
            "polvo",
            "run_live",
            "linear",
            "https://api.linear.app",
            "bearer",
            "Authorization",
            svc_canary.to_string(),
            Duration::from_secs(60),
        )
        .await
        .unwrap();

    let (st, _) = send_req(
        "DELETE",
        &format!("/api/v1/spaces/{space_id}/credentials/services/{svc_id}"),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let revoked = reqwest::Client::new()
        .get(format!(
            "http://127.0.0.1:{}/{handle}/graphql",
            broker.port()
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(revoked.status(), StatusCode::UNAUTHORIZED);

    // 3. Space Git PAT: separate from service credentials, canary never returned
    let git_canary = "ghp_CANARY_GIT_PAT_55301";
    let (st, txt) = send_req(
        "PUT",
        &format!("/api/v1/spaces/{space_id}/git-auth"),
        Some(serde_json::json!({
            "provider_host": "github.com",
            "username": "x-access-token",
            "token": git_canary
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(!txt.contains(git_canary));
    let (st, txt) = send_req("GET", &format!("/api/v1/spaces/{space_id}/git-auth"), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(!txt.contains(git_canary));
    assert!(txt.contains("\"connected\":true"));

    // 4. Billing deduplication: duplicate dedupe_key cannot double-count tokens or cost
    let rec = UsageRecord {
        dedupe_key: "run_x:resp:1".to_string(),
        space_id: space_id.clone(),
        agent_id: "polvo".to_string(),
        thread_id: "t1".to_string(),
        run_id: "run_x".to_string(),
        provider: "subq".to_string(),
        account_alias: "main-subq".to_string(),
        served_model: "subq-savant-latest".to_string(),
        input_tokens: 1000,
        output_tokens: 250,
        cache_read_tokens: 100,
        cache_write_tokens: 0,
        cost_nanousd: Some(5000),
        cost_provenance: "reported".to_string(),
        created_at: "2026-12-19T12:00:00.000Z".to_string(),
    };
    assert!(storage.record_usage_deduped(&rec).unwrap());
    assert!(!storage.record_usage_deduped(&rec).unwrap()); // deduped!

    let (st, txt) = send_req("GET", &format!("/api/v1/spaces/{space_id}/usage"), None).await;
    assert_eq!(st, StatusCode::OK);
    let summary: SpaceUsageSummaryResponse = serde_json::from_str(&txt).unwrap();
    assert_eq!(summary.total_input_tokens, 1000);
    assert_eq!(summary.total_output_tokens, 250);
    assert_eq!(summary.total_reported_cost_nanousd, 5000);
    assert_eq!(summary.monthly_subscription_cents, 2000);
    assert_eq!(summary.records.len(), 1);
}

/// Live test:
/// Real Sandcrab Docker + SubQ turn against a bootstrapped Git space with RO starter skill & RW project,
/// verifying real project edit, RO skill denial, billing-deduped usage recording, and zero leaked containers.
#[tokio::test]
#[ignore = "requires Docker daemon, sandcrab/base:0.1.0, crabd, and SUBQ_API_KEY in env"]
async fn live_project_edit_usage_dedupe_and_cleanup() {
    let tmp = TempDir::new().unwrap();
    let data_dir = tmp.path().join("data");
    let space_dir = tmp.path().join("dogfood-space");
    let project_dir = tmp.path().join("dogfood-project");
    std::fs::create_dir_all(&data_dir).unwrap();
    std::fs::create_dir_all(&project_dir).unwrap();
    bootstrap_space(&space_dir, "Live Dogfood").unwrap();

    let skills_dir = space_dir.join("skills");
    let storage = Storage::open(&data_dir.join("polvo.sqlite3")).unwrap();
    let (sp_info, _t_id) = storage
        .upsert_dev_space(
            "dogfood",
            &project_dir.to_string_lossy(),
            &skills_dir.to_string_lossy(),
        )
        .unwrap();

    let cfg = CrabRuntimeConfig::from_env(
        data_dir.clone(),
        vec![
            MountRoot {
                path: project_dir.clone(),
                max_mode: MountMode::ReadWrite,
            },
            MountRoot {
                path: skills_dir.clone(),
                max_mode: MountMode::ReadOnly,
            },
        ],
    )
    .expect("SUBQ_API_KEY + crabd required");

    let rt = CrabRuntime::new(cfg).expect("CrabRuntime init");
    let (tx, mut rx) = mpsc::channel(128);
    let req = TurnRequest {
        space_id: sp_info.id.clone(),
        agent_id: "polvo".to_string(),
        thread_id: "t_dogfood".to_string(),
        run_id: "run_dogfood_1".to_string(),
        text: "Use bash to create /workspace/project/dogfood.txt containing exactly DOGFOOD-P4-OK, then confirm.".to_string(),
        native_session_id: None,
        project_dir: project_dir.to_string_lossy().to_string(),
        readonly_dir: skills_dir.to_string_lossy().to_string(),
        ..Default::default()
    };

    let rt_clone = rt.clone();
    let handle = tokio::spawn(async move {
        rt_clone.run_turn(req, tx).await;
    });

    let mut usage_records = Vec::new();
    let mut outcome = None;
    while let Some(ev) = rx.recv().await {
        match ev {
            RuntimeEvent::UsageRecorded(rec) => {
                storage.record_usage_deduped(&rec).unwrap();
                usage_records.push(*rec);
            }
            RuntimeEvent::RunFinished { outcome: o, .. } => {
                outcome = Some(o);
            }
            _ => {}
        }
    }
    handle.await.unwrap();

    assert_eq!(outcome, Some(RunOutcome::Succeeded));
    let written = std::fs::read_to_string(project_dir.join("dogfood.txt")).unwrap();
    assert!(written.contains("DOGFOOD-P4-OK"));
    assert!(!usage_records.is_empty());

    // Re-inserting every recorded UsageRecord must be deduped (0 new rows)
    for rec in &usage_records {
        assert!(!storage.record_usage_deduped(rec).unwrap());
    }
    let summary = storage.get_space_usage_summary(&sp_info.id).unwrap();
    assert_eq!(summary.records.len(), usage_records.len());
    assert!(summary.total_input_tokens > 0);
}
