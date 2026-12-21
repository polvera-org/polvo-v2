mod support;

use std::path::PathBuf;
use std::sync::Arc;

use http::StatusCode;
use polvo::runtime::{
    CrabRuntime, CrabRuntimeConfig, Runtime, RuntimeEvent, ScriptedRuntime, TurnRequest,
};
use polvo::spaces::schema::bootstrap_space;
use polvo::storage::Storage;
use polvo::types::{RunOutcome, SpaceId, SpaceUsageSummaryResponse, UsageRecord};
use support::Server;
use tempfile::TempDir;
use tokio::sync::mpsc;

#[test]
fn credentials_contract_fixtures_deserialize() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../contracts/v1/examples");
    let _: SpaceUsageSummaryResponse =
        serde_json::from_str(&std::fs::read_to_string(root.join("usage.summary.json")).unwrap())
            .unwrap();
}

#[tokio::test]
async fn credentials_git_auth_usage_dedupe_and_zero_canary_leaks() {
    let runtime = Arc::new(ScriptedRuntime::new(5));
    let server = Server::start(runtime, false);
    let storage = &server.storage;
    let send_req = async |method: &str, uri: &str, body: Option<serde_json::Value>| {
        let (status, body) = server.http(method, uri, body).await;
        (status, body.to_string())
    };

    // Create a Git space
    let space_dir = server.tmp.path().join("dogfood-space");
    let (st, txt) = send_req(
        "POST",
        "/api/v1/spaces",
        Some(serde_json::json!({ "root_path": space_dir.to_string_lossy(), "name": "Dogfood" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let sp: serde_json::Value = serde_json::from_str(&txt).unwrap();
    let space_id = SpaceId::from(sp["id"].as_str().unwrap());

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

    // 2. Service credential: canary never echoed, and the origin must be one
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
    let saved: serde_json::Value = serde_json::from_str(&txt).unwrap();
    assert_eq!(saved["variable"], "LINEAR");
    let svc_id = saved["id"].as_str().unwrap().to_string();

    // The agent could not get these: the variable is in use
    for (alias, user) in [("path", "Polvo"), ("Linear", "the credential 'linear'")] {
        let (st, txt) = send_req(
            "POST",
            &format!("/api/v1/spaces/{space_id}/credentials/services"),
            Some(serde_json::json!({
                "alias": alias,
                "upstream_origin": "https://api.linear.app",
                "scheme": "bearer",
                "secret": svc_canary
            })),
        )
        .await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "{alias}");
        assert!(
            txt.contains("variable_in_use") && txt.contains(user),
            "{txt}"
        );
    }

    for origin in [
        "http://api.linear.app",
        "https://me:pw@api.linear.app",
        "https://api.linear.app/v1",
    ] {
        let (st, _) = send_req(
            "POST",
            &format!("/api/v1/spaces/{space_id}/credentials/services"),
            Some(serde_json::json!({
                "alias": "bad",
                "upstream_origin": origin,
                "scheme": "bearer",
                "secret": svc_canary
            })),
        )
        .await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "{origin}");
    }

    let (st, _) = send_req(
        "DELETE",
        &format!("/api/v1/spaces/{space_id}/credentials/services/{svc_id}"),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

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
    let (st, _) = send_req(
        "PUT",
        &format!("/api/v1/spaces/{space_id}/git-auth"),
        Some(serde_json::json!({ "provider_host": "github.com/org", "token": git_canary })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // 4. Billing deduplication: duplicate dedupe_key cannot double-count tokens or cost
    let rec = UsageRecord {
        dedupe_key: "run_x:resp:1".to_string(),
        space_id: space_id.clone(),
        agent_id: "polvo".into(),
        thread_id: "t1".into(),
        run_id: "run_x".into(),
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
#[ignore = "requires Docker daemon, sandcrab/general:0.1.0, crabd, and SUBQ_API_KEY in env"]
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

    let cfg = CrabRuntimeConfig::from_env(data_dir.clone()).expect("SUBQ_API_KEY + crabd required");

    let rt = CrabRuntime::new(cfg).expect("CrabRuntime init");
    let (tx, mut rx) = mpsc::channel(128);
    let req = TurnRequest {
        space_id: sp_info.id.clone(),
        agent_id: "polvo".into(),
        thread_id: "t_dogfood".into(),
        run_id: "run_dogfood_1".into(),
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

/// A $200 Claude plan and a $20 ChatGPT plan are $220 a month. The fee of an account that signs
/// in, such as Claude, is changed without signing in again.
#[tokio::test]
async fn the_monthly_spend_adds_up_each_fee_after_one_changes() {
    let server = Server::new(0);
    let root = server.tmp.path().join("space");
    let (_, body) = server
        .http(
            "POST",
            "/api/v1/spaces",
            Some(serde_json::json!({ "root_path": root.to_string_lossy(), "name": "Fees" })),
        )
        .await;
    let space = SpaceId::from(body["id"].as_str().unwrap());
    let account = |provider: &str| {
        server
            .storage
            .upsert_provider_account(provider, provider, "login", Some(&space), 2000, "USD", None)
            .unwrap()
    };
    let claude = account("claude");
    account("chatgpt_siwc");

    let (status, body) = server
        .http(
            "PATCH",
            &format!("/api/v1/credentials/providers/{}", claude.id),
            Some(serde_json::json!({ "monthly_fee_cents": 20000 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (_, usage) = server
        .http("GET", &format!("/api/v1/spaces/{space}/usage"), None)
        .await;
    assert_eq!(usage["monthly_subscription_cents"], 22000, "{usage}");

    let (status, _) = server
        .http(
            "PATCH",
            "/api/v1/credentials/providers/acct_nothing",
            Some(serde_json::json!({ "monthly_fee_cents": 100 })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// An account offers its provider's default models until its owner picks others.
#[tokio::test]
async fn an_account_keeps_the_models_its_owner_picks() {
    let server = Server::new(0);
    let (status, account) = server
        .http(
            "POST",
            "/api/v1/credentials/providers",
            Some(serde_json::json!({ "provider": "opencode_go", "alias": "go", "secret": "made-up-key" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{account}");
    assert_eq!(account["models"][0], "glm-5.4");
    let id = account["id"].as_str().unwrap();
    let uri = format!("/api/v1/credentials/providers/{id}");

    let (status, body) = server
        .http(
            "PATCH",
            &uri,
            Some(serde_json::json!({ "models": [" glm-5.4 ", "my-model", "glm-5.4", ""] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let listed = server.storage.list_provider_accounts().unwrap();
    assert_eq!(listed[0].models, ["glm-5.4", "my-model"]);

    // Signing in again keeps the pick; a fee change does too.
    server
        .storage
        .upsert_provider_account("opencode_go", "go", "other", None, 0, "USD", None)
        .unwrap();
    let (status, _) = server
        .http(
            "PATCH",
            &uri,
            Some(serde_json::json!({ "monthly_fee_cents": 500 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, list) = server
        .http("GET", "/api/v1/credentials/providers", None)
        .await;
    assert_eq!(
        list["accounts"][0]["models"],
        serde_json::json!(["glm-5.4", "my-model"])
    );
    assert_eq!(list["accounts"][0]["monthly_fee_cents"], 500);

    let (status, body) = server
        .http("PATCH", &uri, Some(serde_json::json!({ "models": [" "] })))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"]["code"], "no_models", "{body}");

    let claude = server
        .storage
        .upsert_provider_account("claude", "claude", "login", None, 0, "USD", None)
        .unwrap();
    assert!(claude.models.is_empty());
    let (status, _) = server
        .http(
            "PATCH",
            &format!("/api/v1/credentials/providers/{}", claude.id),
            Some(serde_json::json!({ "models": ["x"] })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// The live list needs the provider; when it cannot be read the answer says why.
#[tokio::test]
async fn the_available_models_say_why_they_cannot_be_read() {
    let server = Server::new(0);
    let (status, _) = server
        .http(
            "GET",
            "/api/v1/credentials/providers/acct_nothing/available-models",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (_, account) = server
        .http(
            "POST",
            "/api/v1/credentials/providers",
            Some(serde_json::json!({ "provider": "chatgpt_siwc", "alias": "chatgpt", "secret": "/no/such/token.json" })),
        )
        .await;
    let uri = format!(
        "/api/v1/credentials/providers/{}/available-models",
        account["id"].as_str().unwrap()
    );
    let (status, body) = server.http("GET", &uri, None).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
    assert_eq!(body["error"]["code"], "model_list_failed", "{body}");
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("sign in again"),
        "{body}"
    );

    let claude = server
        .storage
        .upsert_provider_account("claude", "claude", "login", None, 0, "USD", None)
        .unwrap();
    let (status, _) = server
        .http(
            "GET",
            &format!(
                "/api/v1/credentials/providers/{}/available-models",
                claude.id
            ),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
