//! The settings that every device of the owner shares.

mod support;

use http::StatusCode;
use polvo::types::{LayoutMode, UserSettingsResponse};
use serde_json::json;
use support::Server;

#[test]
fn the_contract_example_deserializes() {
    let text = include_str!("../../../contracts/v1/examples/settings.json");
    let example: UserSettingsResponse = serde_json::from_str(text).unwrap();
    assert_eq!(example.settings.layout, LayoutMode::Friendly);
}

#[tokio::test]
async fn the_layout_is_technical_until_the_owner_saves_another() {
    let server = Server::new(0);
    let uri = "/api/v1/settings";
    let (status, body) = server.http("GET", uri, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!({ "v": 1, "layout": "technical" }));

    let friendly = json!({ "layout": "friendly" });
    let (status, body) = server.http("PUT", uri, Some(friendly)).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (_, body) = server.http("GET", uri, None).await;
    assert_eq!(body["layout"], "friendly");

    let unknown = json!({ "layout": "sideways" });
    let (status, _) = server.http("PUT", uri, Some(unknown)).await;
    assert!(status.is_client_error());
    let (_, body) = server.http("GET", uri, None).await;
    assert_eq!(body["layout"], "friendly");
}
