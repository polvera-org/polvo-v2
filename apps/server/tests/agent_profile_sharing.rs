mod support;

use http::StatusCode;
use polvo::spaces::git::git_run;
use polvo::types::SpaceDetailResponse;
use support::Server;
use tempfile::TempDir;

async fn create_space(h: &Server, path: &std::path::Path, name: &str) -> SpaceDetailResponse {
    let (status, body) = h
        .http(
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
    let h = Server::new(10);
    let tmp = TempDir::new().unwrap();
    let one = create_space(&h, &tmp.path().join("one"), "One").await;
    let two = create_space(&h, &tmp.path().join("two"), "Two").await;

    let (status, created) = h
        .http(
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
        .http(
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
        .http("GET", &format!("/api/v1/spaces/{}", two.id), None)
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
    assert_ne!(linked.id, "polvo".into());

    let (status, renamed) = h
        .http(
            "PATCH",
            &format!("/api/v1/spaces/{}/agents/{ada_id}", one.id),
            Some(serde_json::json!({ "name": "Ada Lovelace" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{renamed}");
    let ada_id = renamed["id"].as_str().unwrap();
    assert_eq!(ada_id, "ada-lovelace");
    let (status, dest) = h
        .http("GET", &format!("/api/v1/spaces/{}", two.id), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let dest: SpaceDetailResponse = serde_json::from_value(dest).unwrap();
    let copy = dest.agents.iter().find(|a| a.name == "Ada Lovelace");
    assert_eq!(copy.unwrap().id.as_str(), ada_id);

    let clone_dir = tmp.path().join("clone");
    copy_dir(&tmp.path().join("one"), &clone_dir);
    let cloned = create_space(&h, &clone_dir, "Clone").await;
    assert!(cloned.is_clone);
    let cloned_ada = cloned
        .agents
        .iter()
        .find(|agent| agent.id.as_str() == ada_id)
        .unwrap();
    assert!(cloned_ada.profile_id.is_none());
}

#[tokio::test]
async fn an_agent_that_leaves_a_space_leaves_the_delegates_lists_too() {
    let h = Server::new(10);
    let tmp = TempDir::new().unwrap();
    let one = create_space(&h, &tmp.path().join("one"), "One").await;
    let two = create_space(&h, &tmp.path().join("two"), "Two").await;
    let agents = format!("/api/v1/spaces/{}/agents", one.id);
    for name in ["Ada", "Milo"] {
        let new_agent = serde_json::json!({ "name": name });
        let (status, body) = h.http("POST", &agents, Some(new_agent)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let ada = format!("{agents}/ada");
    let milo_asks_both = serde_json::json!({ "delegates": ["ada", "polvo"] });
    let share = serde_json::json!({ "space_ids": [one.id, two.id] });
    let unshare = serde_json::json!({ "space_ids": [one.id] });
    for (method, uri, body) in [
        ("PATCH", &format!("{agents}/milo"), Some(milo_asks_both)),
        ("PATCH", &ada, Some(share)),
        ("PATCH", &ada, Some(unshare)),
        ("DELETE", &ada, None),
    ] {
        let (status, body) = h.http(method, uri, body).await;
        assert_eq!(status, StatusCode::OK, "{method} {uri}: {body}");
    }

    for (space, folder, expected) in [
        (
            &one,
            "one",
            vec![("polvo", vec!["milo"]), ("milo", vec!["polvo"])],
        ),
        (&two, "two", vec![("polvo", vec![])]),
    ] {
        let uri = format!("/api/v1/spaces/{}", space.id);
        let (_, body) = h.http("GET", &uri, None).await;
        let space: SpaceDetailResponse = serde_json::from_value(body).unwrap();
        let delegates: Vec<(&str, Vec<&str>)> = space
            .agents
            .iter()
            .map(|a| {
                (
                    a.id.as_str(),
                    a.delegates.iter().map(|d| d.as_str()).collect(),
                )
            })
            .collect();
        assert_eq!(delegates, expected);
        assert!(space.diagnostics.is_empty(), "{:?}", space.diagnostics);
        let unsaved = git_run(
            &tmp.path().join(folder),
            &["status", "--porcelain", "agents"],
        );
        assert_eq!(unsaved.unwrap(), "", "the checkpoint holds every change");
    }
}

#[tokio::test]
async fn cannot_unshare_a_main_agent() {
    let h = Server::new(10);
    let tmp = TempDir::new().unwrap();
    let one = create_space(&h, &tmp.path().join("one"), "One").await;
    let two = create_space(&h, &tmp.path().join("two"), "Two").await;
    let (status, body) = h
        .http(
            "PATCH",
            &format!("/api/v1/spaces/{}/agents/polvo", one.id),
            Some(serde_json::json!({ "space_ids": [two.id] })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
}

/// A space from an older version can be in a project, whose agents can write its Git config. A
/// shared agent must not make Polvo commit there.
#[tokio::test]
async fn a_shared_agent_does_not_write_a_space_that_is_in_a_project() {
    let h = Server::new(10);
    let tmp = TempDir::new().unwrap();
    let app = tmp.path().join("app");
    let one = create_space(&h, &tmp.path().join("one"), "One").await;
    let two = create_space(&h, &app.join("two"), "Two").await;
    let three = create_space(&h, &app.join("three"), "Three").await;
    let agent = format!("/api/v1/spaces/{}/agents/polvo", one.id);
    let share = serde_json::json!({ "space_ids": [one.id, two.id] });
    let (status, body) = h.http("PATCH", &agent, Some(share)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let head = |root: &std::path::Path| polvo::spaces::git::git_run(root, &["rev-parse", "HEAD"]);
    let before = head(&app.join("two")).unwrap();

    // Polvo now refuses to attach it, as `a_folder_that_holds_a_space_cannot_be_a_project` shows.
    let path = app.canonicalize().unwrap();
    h.storage
        .upsert_project_binding(&one.id, "app", "app", &path.to_string_lossy(), "git_repo")
        .unwrap();

    let rename = serde_json::json!({ "name": "Ada" });
    let (status, body) = h.http("PATCH", &agent, Some(rename)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("inside the project")
    );
    assert_eq!(head(&app.join("two")).unwrap(), before);

    // It is renamed in its own space.
    let agent = format!("/api/v1/spaces/{}/agents/ada", one.id);
    let share = serde_json::json!({ "space_ids": [one.id, two.id, three.id] });
    let (status, body) = h.http("PATCH", &agent, Some(share)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(!app.join("three/agents").read_dir().unwrap().any(|entry| {
        std::fs::read_to_string(entry.unwrap().path().join("agent.yaml"))
            .is_ok_and(|yaml| yaml.contains("Ada"))
    }));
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

#[tokio::test]
async fn null_clears_the_picture_and_the_shape_of_an_agent() {
    let h = Server::new(10);
    let tmp = TempDir::new().unwrap();
    let space = create_space(&h, &tmp.path().join("one"), "One").await;
    let path = format!("/api/v1/spaces/{}/agents/{}", space.id, space.agents[0].id);
    let picture = "data:image/png;base64,iVBORw0KGgo=";

    let patch = |body| h.http("PATCH", &path, Some(body));
    let (status, agent) = patch(serde_json::json!({ "avatar": picture, "shape": "star" })).await;
    assert_eq!(status, StatusCode::OK, "{agent}");
    let (_, agent) = patch(serde_json::json!({ "role": "Lead" })).await;
    assert_eq!(
        (&agent["avatar"], &agent["shape"]),
        (&picture.into(), &"star".into())
    );

    let (_, agent) = patch(serde_json::json!({ "avatar": null, "shape": null })).await;
    assert_eq!(
        (agent["avatar"].as_str(), agent["shape"].as_str()),
        (None, None)
    );
}

#[tokio::test]
async fn null_takes_an_agent_off_its_account() {
    let h = Server::new(10);
    let tmp = TempDir::new().unwrap();
    let space = create_space(&h, &tmp.path().join("one"), "One").await;
    let path = format!("/api/v1/spaces/{}/agents/{}", space.id, space.agents[0].id);

    let patch = |body| h.http("PATCH", &path, Some(body));
    let (_, agent) = patch(serde_json::json!({ "account_alias": "work" })).await;
    assert_eq!(agent["account_alias"], "work");
    let (_, agent) = patch(serde_json::json!({ "role": "Lead" })).await;
    assert_eq!(agent["account_alias"], "work");

    let (_, agent) = patch(serde_json::json!({ "account_alias": null })).await;
    assert_eq!(agent["account_alias"].as_str(), None);
}

#[tokio::test]
async fn a_space_to_leave_is_named_when_another_space_does_not_get_the_agent() {
    let h = Server::new(10);
    let tmp = TempDir::new().unwrap();
    let app = tmp.path().join("app");
    let one = create_space(&h, &tmp.path().join("one"), "One").await;
    let research = create_space(&h, &tmp.path().join("research"), "Research").await;
    let two = create_space(&h, &app.join("two"), "Two").await;
    let agent = format!("/api/v1/spaces/{}/agents/polvo", one.id);
    let share = serde_json::json!({ "space_ids": [one.id, research.id] });
    let (status, body) = h.http("PATCH", &agent, Some(share)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // A space in a project is not written.
    let path = app.canonicalize().unwrap();
    h.storage
        .upsert_project_binding(&one.id, "app", "app", &path.to_string_lossy(), "git_repo")
        .unwrap();

    let save = serde_json::json!({ "space_ids": [one.id, two.id] });
    let (status, body) = h.http("PATCH", &agent, Some(save)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let message = body["error"]["message"].as_str().unwrap();
    assert!(
        message.starts_with("Saved here. Two did not get the agent: "),
        "{message}"
    );
    assert!(
        message.ends_with(
            " The agent stays in Research: nothing is taken away until every space has it."
        ),
        "{message}"
    );
}

#[tokio::test]
async fn a_copy_that_cannot_be_linked_is_not_left_in_the_space() {
    // Linking writes the link and then the profile: either write can fail.
    for write in [
        "INSERT ON space_agent_links WHEN NEW.space_id = 'TWO'",
        "UPDATE ON agent_profiles
         WHEN EXISTS (SELECT 1 FROM space_agent_links WHERE space_id = 'TWO')",
    ] {
        refuse_the_link(write).await;
    }
}

async fn refuse_the_link(write: &str) {
    let h = Server::new(10);
    let tmp = TempDir::new().unwrap();
    let one = create_space(&h, &tmp.path().join("one"), "One").await;
    let two = create_space(&h, &tmp.path().join("two"), "Two").await;
    let agents = format!("/api/v1/spaces/{}/agents", one.id);
    let (status, body) = h
        .http("POST", &agents, Some(serde_json::json!({ "name": "Ada" })))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let db = rusqlite::Connection::open(h.services.data_dir.join("polvo.sqlite3")).unwrap();
    let write = write.replace("TWO", two.id.as_str());
    db.execute_batch(&format!(
        "CREATE TRIGGER no_link BEFORE {write} BEGIN SELECT RAISE(FAIL, 'no room'); END"
    ))
    .unwrap();

    let ada = format!("{agents}/ada");
    let share = serde_json::json!({ "space_ids": [one.id, two.id] });
    let (status, body) = h.http("PATCH", &ada, Some(share.clone())).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(
        body["error"]["message"],
        "Saved here. Two did not get the agent: no room."
    );
    assert!(!tmp.path().join("two/agents/ada").exists());

    db.execute_batch("DROP TRIGGER no_link").unwrap();
    let (status, body) = h.http("PATCH", &ada, Some(share)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let uri = format!("/api/v1/spaces/{}", two.id);
    let (_, body) = h.http("GET", &uri, None).await;
    let space: SpaceDetailResponse = serde_json::from_value(body).unwrap();
    let names: Vec<&str> = space.agents.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["Polvo", "Ada"]);

    let leave = serde_json::json!({ "space_ids": [one.id] });
    let (status, body) = h.http("PATCH", &ada, Some(leave)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(!tmp.path().join("two/agents/ada").exists());
}

#[tokio::test]
async fn a_space_does_not_load_while_the_spaces_of_its_agents_cannot_be_read() {
    let h = Server::new(10);
    let tmp = TempDir::new().unwrap();
    let one = create_space(&h, &tmp.path().join("one"), "One").await;
    let two = create_space(&h, &tmp.path().join("two"), "Two").await;
    let uri = format!("/api/v1/spaces/{}", one.id);
    let share = serde_json::json!({ "space_ids": [one.id, two.id] });
    let polvo = format!("{uri}/agents/polvo");
    let (status, body) = h.http("PATCH", &polvo, Some(share)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let db = rusqlite::Connection::open(h.services.data_dir.join("polvo.sqlite3")).unwrap();

    // The profile of the agent, then the links of that profile.
    for (damage, repair) in [
        (
            "ALTER TABLE space_agent_links RENAME TO lost",
            "ALTER TABLE lost RENAME TO space_agent_links",
        ),
        (
            "ALTER TABLE space_agent_links RENAME COLUMN last_synced_revision TO lost",
            "ALTER TABLE space_agent_links RENAME COLUMN lost TO last_synced_revision",
        ),
    ] {
        db.execute_batch(damage).unwrap();
        let (status, body) = h.http("GET", &uri, None).await;
        assert_eq!(
            status,
            StatusCode::INTERNAL_SERVER_ERROR,
            "{damage}: {body}"
        );
        let message = body["error"]["message"].as_str().unwrap();
        assert!(
            message.starts_with("Polvo could not read in which spaces the agents are: "),
            "{message}"
        );

        db.execute_batch(repair).unwrap();
        let (status, body) = h.http("GET", &uri, None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let space: SpaceDetailResponse = serde_json::from_value(body).unwrap();
        let assigned = space.memberships[0].spaces.iter().filter(|s| s.assigned);
        assert_eq!(assigned.count(), 2);
    }
}

#[tokio::test]
async fn a_space_that_cannot_be_read_is_still_listed_and_stops_no_other_space() {
    let h = Server::new(10);
    let tmp = TempDir::new().unwrap();
    let one = create_space(&h, &tmp.path().join("one"), "One").await;
    let two = create_space(&h, &tmp.path().join("two"), "Two").await;
    create_space(&h, &tmp.path().join("other"), "Other").await;
    let uri = format!("/api/v1/spaces/{}", one.id);
    let share = serde_json::json!({ "space_ids": [one.id, two.id] });
    let polvo = format!("{uri}/agents/polvo");
    let (status, body) = h.http("PATCH", &polvo, Some(share)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let db = rusqlite::Connection::open(h.services.data_dir.join("polvo.sqlite3")).unwrap();

    // First the space that shares nothing with this one, then also the one that has its agent.
    for name in ["Other", "Two"] {
        let damage = "UPDATE spaces SET is_clone = 'lost' WHERE name = ?1";
        assert_eq!(db.execute(damage, [name]).unwrap(), 1);
        let (status, body) = h.http("GET", &uri, None).await;
        assert_eq!(status, StatusCode::OK, "{name}: {body}");
        let space: SpaceDetailResponse = serde_json::from_value(body).unwrap();
        let spaces = space.memberships[0].spaces.iter();
        let mut assigned: Vec<_> = spaces.map(|s| (s.name.as_str(), s.assigned)).collect();
        assigned.sort();
        assert_eq!(
            assigned,
            [("One", true), ("Other", false), ("Two", true)],
            "{name}"
        );
    }
}
