mod support;

use std::collections::BTreeSet;
use std::path::PathBuf;

use http::StatusCode;
use polvo::spaces::git::git_run;
use polvo::types::{
    FileReadResponse, GitHistoryResponse, RevisionConflictEnvelope, SpaceDetailResponse,
    WikiLinksResponse, WikiSearchResponse, WikiSearchSetup,
};
use support::{Fixture, Server};
use tempfile::TempDir;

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
    let _: WikiSearchSetup = serde_json::from_str(
        &std::fs::read_to_string(root.join("wiki-search.setup.json")).unwrap(),
    )
    .unwrap();
}

#[tokio::test]
async fn reopen_move_clone_external_edit_conflict_and_wiki() {
    let h = Server::new(10);
    let tmp = TempDir::new().unwrap();
    let space1_dir = tmp.path().join("space-one");
    let proj_dir = tmp.path().join("ordinary-proj");
    std::fs::create_dir_all(&proj_dir).unwrap();
    std::fs::write(proj_dir.join("notes.md"), "# Project Notes\n").unwrap();

    // 1. Create Git space via HTTP
    let (status, body) = h
        .http(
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
    assert_eq!(detail.main_agent_id, "polvo".into());
    assert_eq!(detail.agents.len(), 1);
    let space1_id = detail.id.clone();

    // 2. Attach ordinary project folder
    let (status, body) = h
        .http(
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
        .http("GET", &format!("/api/v1/spaces/{space1_id}"), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let settings_view: SpaceDetailResponse = serde_json::from_value(body).unwrap();
    let (status, body) = h
        .http(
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
        .http(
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
        .http(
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
        .http(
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
        .http(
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
        .http("GET", &format!("/api/v1/spaces/{space1_id}/history"), None)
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
        .http(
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
        .http(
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

#[tokio::test]
async fn the_owner_turns_the_network_of_a_space_off() {
    let fx = Fixture::new(0);
    let uri = format!("/api/v1/spaces/{}", fx.space_id);
    let yaml = fx.space_dir.join("space.yaml");

    // A space from before the setting has no `network` line.
    let old = std::fs::read_to_string(&yaml)
        .unwrap()
        .replace("network: true\n", "");
    assert!(!old.contains("network"));
    std::fs::write(&yaml, old).unwrap();
    let (_, detail) = fx.http("GET", &uri, None).await;
    assert_eq!(detail["network"], true);

    let (status, detail) = fx
        .http("PATCH", &uri, Some(serde_json::json!({ "network": false })))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["network"], false);
    assert!(
        std::fs::read_to_string(&yaml)
            .unwrap()
            .contains("network: false")
    );

    // Another setting leaves it alone.
    let (_, detail) = fx
        .http(
            "PATCH",
            &uri,
            Some(serde_json::json!({ "name": "Renamed" })),
        )
        .await;
    assert_eq!(detail["network"], false);
}

#[tokio::test]
async fn removing_a_project_takes_it_out_of_the_space_and_leaves_its_folder_alone() {
    let fx = Fixture::new(0);
    let space = format!("/api/v1/spaces/{}", fx.space_id);
    let folder = fx.tmp.path().join("notes");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("keep.md"), "mine").unwrap();
    let attach = serde_json::json!({ "local_path": folder, "alias": "notes" });
    let (status, body) = fx
        .http("POST", &format!("{space}/projects"), Some(attach))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let described = fx.space_dir.join("projects/notes.yaml");

    // An ID is never a path.
    let odd = format!("{space}/projects/..%2Fprojects%2Fnotes");
    fx.http("DELETE", &odd, None).await;
    assert!(described.is_file());

    let (status, body) = fx
        .http("DELETE", &format!("{space}/projects/notes"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, detail) = fx.http("GET", &space, None).await;
    assert_eq!(detail["projects"], serde_json::json!([]));
    assert!(!described.exists());
    assert_eq!(
        std::fs::read_to_string(folder.join("keep.md")).unwrap(),
        "mine"
    );
    let (_, history) = fx.http("GET", &format!("{space}/history"), None).await;
    assert!(history.to_string().contains("Remove project notes"));
}

/// Agents know a project by its alias, so another folder must not take the place of the first.
#[tokio::test]
async fn a_second_folder_with_the_alias_of_a_project_is_refused_until_the_first_is_gone() {
    let fx = Fixture::new(0);
    let space = format!("/api/v1/spaces/{}", fx.space_id);
    let root = fx.tmp.path().canonicalize().unwrap();
    let folder = |name: &str| {
        let folder = root.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    };
    let add = async |path: &std::path::Path, alias: Option<&str>| {
        let body = serde_json::json!({ "local_path": path, "alias": alias });
        fx.http("POST", &format!("{space}/projects"), Some(body))
            .await
    };
    let paths = async || {
        let (_, detail) = fx.http("GET", &space, None).await;
        let projects = detail["projects"].as_array().unwrap().iter();
        projects
            .map(|project| project["path"].as_str().unwrap().to_string())
            .collect::<BTreeSet<_>>()
    };
    let (first, second) = (folder("a/app"), folder("b/app"));
    let (status, body) = add(&first, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let described = fx.space_dir.join("projects/app.yaml");
    let before = std::fs::read_to_string(&described).unwrap();

    // The name of the folder, the alias as typed, and another way to write it.
    for alias in [None, Some("app"), Some(" App ")] {
        let (status, body) = add(&second, alias).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{alias:?}: {body}");
        assert_eq!(body["error"]["code"], "project_attach_failed");
        assert_eq!(
            body["error"]["message"],
            format!(
                "The alias 'app' is taken by the project {}. Choose another alias.",
                first.display()
            )
        );
    }
    let in_space = |folders: &[&std::path::Path]| {
        let folders = folders.iter();
        folders
            .map(|folder| folder.to_str().unwrap().to_string())
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(paths().await, in_space(&[&first]));
    assert_eq!(std::fs::read_to_string(&described).unwrap(), before);
    assert!(!second.join(".git").exists(), "a refusal changes no folder");

    // The same folder again, and the second one with an alias of its own.
    let (status, body) = add(&first, Some("app")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = add(&second, Some("app-b")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(paths().await, in_space(&[&first, &second]));

    // Polvo tells people to add a project again when its folder is gone or became a link.
    let moved = root.join("moved");
    std::fs::rename(&first, &moved).unwrap();
    let (status, body) = add(&moved, Some("app")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let linked = root.join("linked");
    std::fs::rename(&moved, &linked).unwrap();
    std::os::unix::fs::symlink(&linked, &moved).unwrap();
    let (status, body) = add(&moved, Some("app")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(paths().await, in_space(&[&linked, &second]));

    // An alias without a letter or digit of ASCII gets a random id, and is still one alias.
    let (status, body) = add(&folder("c"), Some("日本")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = add(&folder("d"), Some("日本")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}

/// The page sends the end of a typed path as the alias, and `/home/ana/app/..` ends in a place, not in a name.
#[tokio::test]
async fn an_alias_that_means_a_folder_is_refused() {
    let fx = Fixture::new(0);
    let space = format!("/api/v1/spaces/{}", fx.space_id);
    let folder = fx.tmp.path().canonicalize().unwrap().join("app");
    std::fs::create_dir_all(&folder).unwrap();
    for alias in [".", "..", " .. ", "~"] {
        let body = serde_json::json!({ "local_path": folder.join("."), "alias": alias });
        let (status, body) = fx
            .http("POST", &format!("{space}/projects"), Some(body))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{alias:?}: {body}");
        assert_eq!(body["error"]["code"], "project_attach_failed");
        assert_eq!(
            body["error"]["message"],
            format!(
                "'{}' cannot be the alias of a project. Choose another alias.",
                alias.trim()
            )
        );
    }
    let (_, detail) = fx.http("GET", &space, None).await;
    assert_eq!(detail["projects"], serde_json::json!([]));
    assert!(!folder.join(".git").exists(), "a refusal changes no folder");

    // Without an alias it is the name of the real folder.
    let body = serde_json::json!({ "local_path": folder.join(".") });
    let (status, body) = fx
        .http("POST", &format!("{space}/projects"), Some(body))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["projects"][0]["alias"], "app");
}
