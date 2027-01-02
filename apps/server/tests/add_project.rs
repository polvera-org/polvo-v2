//! What adding a project to a space does to its folder, to the other projects and to the agents.

mod support;

use std::path::{Path, PathBuf};
use std::time::Duration;

use http::StatusCode;
use serde_json::{Value, json};
use support::Fixture;

fn root(fx: &Fixture) -> PathBuf {
    fx.tmp.path().canonicalize().unwrap()
}

async fn add(fx: &Fixture, folder: &Path, alias: &str) -> (StatusCode, Value) {
    let uri = format!("/api/v1/spaces/{}/projects", fx.space_id);
    let body = json!({ "local_path": folder, "alias": alias });
    fx.http("POST", &uri, Some(body)).await
}

async fn added(fx: &Fixture, folder: &Path, alias: &str) -> Value {
    let (status, body) = add(fx, folder, alias).await;
    assert_eq!(status, StatusCode::OK, "{alias}: {body}");
    body
}

async fn refused(fx: &Fixture, folder: &Path, alias: &str) -> String {
    let (status, body) = add(fx, folder, alias).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{alias}: {body}");
    assert_eq!(body["error"]["code"], "project_attach_failed");
    body["error"]["message"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn two_folders_added_at_once_with_one_alias_do_not_replace_each_other() {
    let fx = Fixture::new(0);
    let (first, second) = (root(&fx).join("first"), root(&fx).join("second"));
    std::fs::create_dir(&first).unwrap();
    // Its first history takes a while.
    for file in 0..3000 {
        std::fs::write(first.join(format!("{file}.txt")), file.to_string()).unwrap();
    }
    let add_second = async {
        while !first.join(".git").exists() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        refused(&fx, &second, "app").await
    };
    let (space, message) = tokio::join!(added(&fx, &first, "app"), add_second);
    assert_eq!(space["projects"][0]["path"], first.to_str().unwrap());
    assert!(
        message.starts_with("The alias 'app' is taken by"),
        "{message}"
    );
}

#[tokio::test]
async fn a_refusal_leaves_no_folder_behind_that_was_not_there() {
    let fx = Fixture::new(0);
    let project = root(&fx).join("project");
    added(&fx, &project, "app").await;
    let empty = root(&fx).join("empty");
    std::fs::create_dir(&empty).unwrap();

    for (folder, alias) in [
        (root(&fx).join("new/deep"), "app"),
        (root(&fx).join("new/../other"), ".."),
        (project.join("inside"), "inside"),
        (fx.space_dir.join("inside"), "space"),
        (empty.clone(), "app"),
    ] {
        refused(&fx, &folder, alias).await;
    }
    for gone in ["new", "other", "project/inside"] {
        assert!(!root(&fx).join(gone).exists(), "{gone}");
    }
    assert!(!fx.space_dir.join("inside").exists());
    assert!(empty.is_dir(), "it was there before");
}

// Until the request makes `new`, a path through `new/..` looks as if nothing is there.
#[tokio::test]
async fn a_refusal_keeps_an_empty_folder_reached_through_one_it_made() {
    let fx = Fixture::new(0);
    let keep = root(&fx).join("keep");
    std::fs::create_dir(&keep).unwrap();

    refused(&fx, &root(&fx).join("new/../keep"), "..").await;
    assert!(keep.is_dir(), "it was there before");
    assert!(!root(&fx).join("new").exists());
}

#[tokio::test]
async fn a_refusal_keeps_an_empty_folder_reached_through_a_link() {
    let fx = Fixture::new(0);
    let kept = root(&fx).join("far/kept");
    std::fs::create_dir_all(&kept).unwrap();
    std::os::unix::fs::symlink(root(&fx).join("far"), root(&fx).join("link")).unwrap();

    refused(&fx, &root(&fx).join("new/../link/kept"), "..").await;
    assert!(kept.is_dir(), "it was there before");
    assert!(!root(&fx).join("new").exists());
}

/// The projects that the agents of the space list, by agent.
async fn lists(fx: &Fixture) -> Value {
    let uri = format!("/api/v1/spaces/{}", fx.space_id);
    let (status, space) = fx.http("GET", &uri, None).await;
    assert_eq!(status, StatusCode::OK, "{space}");
    let agents = space["agents"].as_array().unwrap().iter();
    let list = |agent: &Value| {
        (
            agent["name"].as_str().unwrap().into(),
            agent["projects"].clone(),
        )
    };
    Value::Object(agents.map(list).collect())
}

async fn give(fx: &Fixture, agent: &str, projects: Value) {
    let uri = format!("/api/v1/spaces/{}/agents/{agent}", fx.space_id);
    let body = json!({ "projects": projects });
    let (status, body) = fx.http("PATCH", &uri, Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn a_new_project_goes_to_no_agent_that_still_lists_an_old_one_of_that_name() {
    let fx = Fixture::new(0);
    let space = format!("/api/v1/spaces/{}", fx.space_id);
    let ada = json!({ "name": "Ada" });
    let (status, body) = fx.http("POST", &format!("{space}/agents"), Some(ada)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    added(&fx, &root(&fx).join("site"), "site").await;
    added(&fx, &root(&fx).join("old"), "app").await;
    give(&fx, "ada", json!(["app", "site"])).await;
    let uri = format!("{space}/projects/app");
    let (status, body) = fx.http("DELETE", &uri, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // A refused one changes no agent.
    refused(&fx, &root(&fx).join("site"), "..").await;
    assert_eq!(
        lists(&fx).await,
        json!({ "Polvo": [], "Ada": ["app", "site"] })
    );

    let body = added(&fx, &root(&fx).join("new"), "app").await;
    assert_eq!(body["agents"][1]["projects"], json!(["site"]));
    assert_eq!(lists(&fx).await, json!({ "Polvo": [], "Ada": ["site"] }));
    let status = polvo::spaces::git::git_run(&fx.space_dir, &["status", "--porcelain"]);
    assert_eq!(status.unwrap(), "", "the change is in the history");
}

#[tokio::test]
async fn a_project_that_gets_its_folder_again_keeps_its_agents() {
    let fx = Fixture::new(0);
    let old = root(&fx).join("old");
    added(&fx, &old, "app").await;
    give(&fx, "polvo", json!(["app"])).await;

    std::fs::remove_dir_all(&old).unwrap();
    added(&fx, &root(&fx).join("moved"), "app").await;
    assert_eq!(lists(&fx).await, json!({ "Polvo": ["app"] }));

    // A copy of the space on another computer has the file of the project and no folder for it.
    fx.storage
        .delete_project_binding(&fx.space_id, "app")
        .unwrap();
    added(&fx, &root(&fx).join("here"), "app").await;
    assert_eq!(lists(&fx).await, json!({ "Polvo": ["app"] }));
}

#[tokio::test]
async fn a_project_in_the_space_keeps_its_alias_and_is_there_once() {
    let fx = Fixture::new(0);
    let app = root(&fx).join("app");
    added(&fx, &app, "app").await;
    give(&fx, "polvo", json!(["app"])).await;
    let message = refused(&fx, &app, "App").await;
    assert_eq!(
        message,
        "This space already has the project 'app'. Write its alias the same way, or choose another alias."
    );
    let body = added(&fx, &app, "app").await;
    assert_eq!(body["projects"].as_array().unwrap().len(), 1);
    assert_eq!(body["projects"][0]["alias"], "app");

    // An alias without a letter or digit of ASCII gives no id of its own.
    let docs = root(&fx).join("docs");
    added(&fx, &docs, "日本").await;
    let body = added(&fx, &docs, "日本").await;
    assert_eq!(body["projects"].as_array().unwrap().len(), 2, "{body}");
}

/// An agent can write in `projects/`, so an id there is not a path that Polvo writes to.
#[tokio::test]
async fn an_id_in_the_file_of_a_project_leads_to_no_other_folder() {
    let fx = Fixture::new(0);
    let odd = "id: ../agents/polvo/agent\nalias: app\n";
    std::fs::write(fx.space_dir.join("projects/odd.yaml"), odd).unwrap();
    let agent = fx.space_dir.join("agents/polvo/agent.yaml");
    let before = std::fs::read_to_string(&agent).unwrap();
    added(&fx, &root(&fx).join("app"), "app").await;
    assert_eq!(std::fs::read_to_string(&agent).unwrap(), before);
    assert!(fx.space_dir.join("projects/app.yaml").is_file());
}
