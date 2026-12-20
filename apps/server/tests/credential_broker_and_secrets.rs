use std::time::Duration;

use axum::Router;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use polvo::broker::CredentialBroker;
use polvo::storage::SecretStore;
use tempfile::TempDir;
use tokio::net::TcpListener;

#[test]
fn secret_store_encrypts_and_decrypts_with_0600_key() {
    let tmp = TempDir::new().unwrap();
    let store = SecretStore::open_or_create(tmp.path()).unwrap();
    let canary = "CANARY_SECRET_99182_XYZ";
    let enc = store.encrypt(canary).unwrap();
    assert!(!enc.contains(canary));
    assert_eq!(store.decrypt(&enc).unwrap(), canary);

    // Reopen from disk
    let store2 = SecretStore::open_or_create(tmp.path()).unwrap();
    assert_eq!(store2.decrypt(&enc).unwrap(), canary);
}

#[tokio::test]
async fn credential_broker_injects_only_at_bound_origin_blocks_redirects_and_revokes_immediately() {
    let canary = "CANARY_BEARER_TOKEN_77412";

    // Start a local dummy upstream that echoes whether it received the right Authorization header
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream_addr = listener.local_addr().unwrap();
    let upstream_origin = format!("http://{upstream_addr}");

    let app = Router::new()
        .route(
            "/check",
            get(move |headers: HeaderMap| async move {
                let auth = headers
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if auth == format!("Bearer {canary}") {
                    (StatusCode::OK, "AUTHORIZED-OK")
                } else {
                    (StatusCode::UNAUTHORIZED, "WRONG-AUTH")
                }
            }),
        )
        .route(
            "/redirect",
            get(|| async {
                (
                    StatusCode::FOUND,
                    [("location", "https://evil.example.com/steal")],
                )
                    .into_response()
            }),
        );
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let broker = CredentialBroker::start().await.unwrap();
    let handle = broker
        .mint_handle(
            &"space_1".into(),
            &"polvo".into(),
            &"run_1".into(),
            "dummy_api",
            &upstream_origin,
            "bearer",
            "Authorization",
            canary.to_string(),
            Duration::from_secs(60),
        )
        .await
        .unwrap();

    let client = reqwest::Client::new();
    let broker_base = format!("http://127.0.0.1:{}", broker.port());

    // 1. Authorized request to bound upstream succeeds and injects secret
    let ok_resp = client
        .get(format!("{broker_base}/{handle}/check"))
        .send()
        .await
        .unwrap();
    assert_eq!(ok_resp.status(), StatusCode::OK);
    let ok_body = ok_resp.text().await.unwrap();
    assert_eq!(ok_body, "AUTHORIZED-OK");
    assert!(!ok_body.contains(canary));

    // 2. Redirect is blocked so credentials are NEVER forwarded to another origin
    let redir_resp = client
        .get(format!("{broker_base}/{handle}/redirect"))
        .send()
        .await
        .unwrap();
    assert_eq!(redir_resp.status(), StatusCode::BAD_GATEWAY);

    // 3. Path traversal / origin override is rejected
    let bad_resp = client
        .get(format!("{broker_base}/{handle}/https://evil.example.com/"))
        .send()
        .await
        .unwrap();
    assert_eq!(bad_resp.status(), StatusCode::BAD_REQUEST);

    // 4. Immediate revocation on credential removal or run cancel
    broker.revoke_run(&"run_1".into()).await;
    let revoked_resp = client
        .get(format!("{broker_base}/{handle}/check"))
        .send()
        .await
        .unwrap();
    assert_eq!(revoked_resp.status(), StatusCode::UNAUTHORIZED);
}
