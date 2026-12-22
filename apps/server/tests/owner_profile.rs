//! What Polvo knows about its owner: `profile.json` in the data folder and its two routes.

mod support;

use std::path::PathBuf;

use axum::body::Body;
use http::{Request, StatusCode, header};
use polvo::spaces::owner::read_owner_profile;
use polvo::types::Language;
use serde_json::{Value, json};
use support::Server;
use tower::ServiceExt;

const PROFILE: &str = "/api/v1/profile";

fn defaults() -> Value {
    json!({ "v": 1, "name": "", "language": null })
}

fn profile_file(server: &Server) -> PathBuf {
    server.services.data_dir.join("profile.json")
}

async fn read(server: &Server) -> Value {
    let (status, body) = server.http("GET", PROFILE, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

async fn save(server: &Server, name: &str, language: Value) -> (StatusCode, Value) {
    let profile = json!({ "name": name, "language": language });
    server.http("PUT", PROFILE, Some(profile)).await
}

#[tokio::test]
async fn a_new_polvo_knows_no_name_and_no_language() {
    let server = Server::new(0);
    assert_eq!(read(&server).await, defaults());
}

#[tokio::test]
async fn a_saved_profile_is_trimmed_and_kept_in_a_file() {
    let server = Server::new(0);

    let (status, _) = save(&server, "  Maria \n", json!("pt-BR")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let saved = json!({ "v": 1, "name": "Maria", "language": "pt-BR" });
    assert_eq!(read(&server).await, saved);
    // The file is all that a new server has.
    let kept = read_owner_profile(&server.services.data_dir);
    assert_eq!(kept.name.as_str(), "Maria");
    assert_eq!(kept.language, Some(Language::PtBr));

    let (status, _) = save(&server, "", json!(null)).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(read(&server).await, defaults());
}

#[tokio::test]
async fn a_name_is_one_line_of_at_most_80_characters() {
    let server = Server::new(0);
    let longest = "é".repeat(80);
    let (status, _) = save(&server, &longest, json!("en-US")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    for name in [
        &"a".repeat(81),
        "Ma\nria",
        "Ma\rria",
        "Ma\tria",
        "Ma\u{2028}ria",
        "Ma\u{2029}ria",
    ] {
        let (status, body) = save(&server, name, json!(null)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{name:?}");
        assert_eq!(body["error"]["code"], "invalid_name", "{body}");
    }

    let unchanged = json!({ "v": 1, "name": longest, "language": "en-US" });
    assert_eq!(read(&server).await, unchanged);
}

#[tokio::test]
async fn an_unknown_language_is_refused() {
    let server = Server::new(0);
    let (status, _) = save(&server, "Maria", json!("fr-FR")).await;
    assert!(status.is_client_error(), "{status}");
    assert_eq!(read(&server).await, defaults());
}

#[tokio::test]
async fn a_broken_file_gives_the_defaults_and_stays() {
    let server = Server::new(0);
    for text in ["not json", r#"{"name":"a\nb","language":"pt-BR"}"#] {
        std::fs::write(profile_file(&server), text).unwrap();
        assert_eq!(read(&server).await, defaults(), "{text}");
        let kept = std::fs::read_to_string(profile_file(&server)).unwrap();
        assert_eq!(kept, text);
    }
}

#[tokio::test]
async fn the_profile_needs_the_login() {
    let server = Server::new(0);
    save(&server, "Maria", json!("pt-BR")).await;

    for method in ["GET", "PUT"] {
        let request = Request::builder()
            .method(method)
            .uri(PROFILE)
            .header(header::HOST, "127.0.0.1:4141")
            .header(header::ORIGIN, "http://127.0.0.1:4141")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"name":"","language":null}"#))
            .unwrap();
        let answer = server.app.clone().oneshot(request).await.unwrap();
        assert_eq!(answer.status(), StatusCode::UNAUTHORIZED, "{method}");
    }
    assert_eq!(read(&server).await["name"], "Maria");

    let (_, status) = server.http("GET", "/api/v1/auth", None).await;
    let keys: Vec<_> = status.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["password_set", "v"]);
}
