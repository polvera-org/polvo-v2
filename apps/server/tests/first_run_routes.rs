//! The routes of the first run: the folder picker and the check of a model account.

mod support;

use axum::body::Body;
use http::{Request, StatusCode, header};
use polvo::types::FolderListResponse;
use serde_json::json;
use support::Server;
use tower::ServiceExt;

fn folders_uri(path: &str) -> String {
    let encoded: String = url::form_urlencoded::byte_serialize(path.as_bytes()).collect();
    format!("/api/v1/folders?path={encoded}")
}

#[test]
fn the_contract_example_of_a_folder_listing_deserializes() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../contracts/v1/examples/folders.list.json"
    );
    let listing: FolderListResponse =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(listing.folders.len(), 2);
}

#[tokio::test]
async fn the_folder_picker_lists_folders_only_and_skips_dot_folders() {
    let server = Server::new(0);
    let root = server.tmp.path().join("pick");
    for dir in ["beta", "Alpha", ".hidden", "gamma/inner"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    std::fs::write(root.join("notes.md"), "a file").unwrap();

    let (status, body) = server
        .http("GET", &folders_uri(&root.to_string_lossy()), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let names: Vec<&str> = body["folders"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Alpha", "beta", "gamma"]);
    assert_eq!(body["path"], root.to_string_lossy().as_ref());
    assert_eq!(body["parent"], server.tmp.path().to_string_lossy().as_ref());
    assert_eq!(
        body["folders"][0]["path"],
        root.join("Alpha").to_string_lossy().as_ref()
    );
}

#[tokio::test]
async fn a_folder_that_does_not_exist_yet_lists_its_nearest_parent() {
    let server = Server::new(0);
    let missing = server.tmp.path().join("Polvo").join("My space");
    let (status, body) = server
        .http("GET", &folders_uri(&missing.to_string_lossy()), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["path"], server.tmp.path().to_string_lossy().as_ref());
}

#[tokio::test]
async fn without_a_path_the_picker_starts_at_home_and_refuses_a_relative_path() {
    let server = Server::new(0);
    let (status, body) = server.http("GET", "/api/v1/folders", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let home = directories::BaseDirs::new()
        .unwrap()
        .home_dir()
        .to_path_buf();
    assert_eq!(body["path"], home.to_string_lossy().as_ref());

    let (status, body) = server.http("GET", &folders_uri("spaces/team"), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "invalid_path");
}

#[tokio::test]
async fn the_folder_picker_needs_the_login() {
    let server = Server::new(0);
    let request = Request::builder()
        .uri("/api/v1/folders")
        .header(header::HOST, "127.0.0.1:4141")
        .body(Body::empty())
        .unwrap();
    let response = server.app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_account_check_finds_the_account_and_passes_in_the_scripted_runtime() {
    let server = Server::new(0);
    let (status, body) = server
        .http(
            "POST",
            "/api/v1/credentials/providers/nope/check",
            Some(json!({ "model": "subq-savant-latest" })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");

    let (status, account) = server
        .http(
            "POST",
            "/api/v1/credentials/providers",
            Some(json!({ "provider": "subq", "alias": "subq", "secret": "made-up-key" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{account}");
    let id = account["id"].as_str().unwrap();
    let (status, body) = server
        .http(
            "POST",
            &format!("/api/v1/credentials/providers/{id}/check"),
            Some(json!({ "model": "subq-savant-latest" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
}
