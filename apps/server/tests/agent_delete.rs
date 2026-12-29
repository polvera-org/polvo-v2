//! An agent is deleted only when no turn of it runs: the files of a turn are saved when it ends,
//! into the folder of its agent.

mod support;

use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use http::StatusCode;
use polvo::spaces::git::git_run;
use polvo::types::{RunId, RunOutcome, ThreadId};
use serde_json::{Value, json};
use support::Fixture;

const WORKING: &str = "This agent is working. Delete it when it is done.";

impl Fixture {
    async fn delete_brain(&self) -> (StatusCode, Value) {
        let uri = format!("/api/v1/spaces/{}/agents/brain", self.space_id);
        self.http("DELETE", &uri, None).await
    }

    fn has_brain(&self) -> bool {
        self.space_dir.join("agents/brain/agent.yaml").is_file()
    }

    /// Brain, and a turn of it that has not ended.
    fn brain_at_work(&self) -> (ThreadId, RunId) {
        self.add_agent("brain", "Brain");
        let chat = (self.storage).create_thread(&self.space_id, &"brain".into(), "Plans");
        let chat = chat.unwrap().id;
        let queued = (self.storage)
            .enqueue_send(&self.space_id, "owner", &"r1".into(), &chat, "Go", "hash")
            .unwrap();
        (chat, queued.ack.run_id)
    }

    /// The spaces Two and Three, each with a copy of Brain. Two is the first to hear of a change.
    async fn shared_with_two_and_three(&self) -> [(String, PathBuf); 2] {
        let mut spaces = Vec::new();
        for title in ["Two", "Three"] {
            let root = self.tmp.path().join(title);
            let body = json!({ "root_path": root, "name": title });
            let (status, space) = self.http("POST", "/api/v1/spaces", Some(body)).await;
            assert_eq!(status, StatusCode::OK, "{space}");
            spaces.push((space["id"].as_str().unwrap().to_string(), root));
        }
        self.add_agent("brain", "Brain");
        let brain = format!("/api/v1/spaces/{}/agents/brain", self.space_id);
        // One at a time, for their order.
        let mut ids = vec![self.space_id.as_str()];
        for (id, _) in &spaces {
            ids.push(id);
            let share = json!({ "space_ids": ids });
            let (status, body) = self.http("PATCH", &brain, Some(share)).await;
            assert_eq!(status, StatusCode::OK, "{body}");
        }
        spaces.try_into().unwrap()
    }

    /// A turn of the copy of Brain in another space, which has not ended.
    fn at_work_in(&self, space_id: &str) {
        let space_id = space_id.into();
        let chat = (self.storage).create_thread(&space_id, &"brain".into(), "Plans");
        (self.storage)
            .enqueue_send(
                &space_id,
                "owner",
                &"r1".into(),
                &chat.unwrap().id,
                "Go",
                "hash",
            )
            .unwrap();
    }
}

/// A folder in the agent's folder whose file cannot be removed, until this is dropped.
struct Stuck(PathBuf);

impl Stuck {
    fn in_folder(agent_dir: &Path) -> Self {
        let dir = agent_dir.join("kept");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("note.md"), "Kept").unwrap();
        std::fs::set_permissions(&dir, Permissions::from_mode(0o500)).unwrap();
        Self(dir)
    }
}

impl Drop for Stuck {
    fn drop(&mut self) {
        let _ = std::fs::set_permissions(&self.0, Permissions::from_mode(0o700));
    }
}

fn commits(root: &Path) -> String {
    git_run(root, &["log", "--format=%s"]).unwrap()
}

#[tokio::test]
async fn an_agent_stays_while_a_turn_of_it_runs() {
    let fx = Fixture::new(0);
    let (chat, run) = fx.brain_at_work();

    let (status, body) = fx.delete_brain().await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "agent_busy");
    assert_eq!(body["error"]["message"], WORKING);
    assert_eq!(body["error"]["thread_id"], chat.as_str());
    assert!(fx.has_brain());

    fx.storage
        .record_run_finished(&fx.space_id, &chat, &run, RunOutcome::Cancelled, None)
        .unwrap();
    let (status, body) = fx.delete_brain().await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(!fx.has_brain());
}

#[tokio::test]
async fn a_turn_that_a_restart_cut_off_does_not_keep_its_agent() {
    let fx = Fixture::new(0);
    fx.brain_at_work();
    fx.storage.mark_interrupted_on_startup().unwrap();

    let (status, body) = fx.delete_brain().await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn what_a_delete_that_was_cut_short_left_behind_can_be_deleted() {
    let fx = Fixture::new(0);
    fx.add_agent("brain", "Brain");
    std::fs::remove_file(fx.space_dir.join("agents/brain/agent.yaml")).unwrap();

    let (status, body) = fx.delete_brain().await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(!fx.space_dir.join("agents/brain").exists());
}

/// Space access takes an agent out of a space too. What else the save changes still reaches the
/// spaces that keep it.
#[tokio::test]
async fn a_space_where_the_agent_works_keeps_it_and_the_others_still_get_its_new_name() {
    let fx = Fixture::new(0);
    let [(two, two_root), (three, three_root)] = fx.shared_with_two_and_three().await;
    let brain = format!("/api/v1/spaces/{}/agents/brain", fx.space_id);
    let name_in = |root: &std::path::Path, agent: &str| {
        let yaml = std::fs::read_to_string(root.join("agents").join(agent).join("agent.yaml"));
        let yaml: serde_yaml::Value = serde_yaml::from_str(&yaml.unwrap()).unwrap();
        yaml["name"].as_str().unwrap().to_string()
    };
    fx.at_work_in(&two);

    let save = json!({ "name": "Nexo", "space_ids": [fx.space_id, three] });
    let (status, body) = fx.http("PATCH", &brain, Some(save)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "agent_busy");
    assert_eq!(
        body["error"]["message"],
        "Saved here. The agent stays in Two: it is working there. Save again later."
    );
    assert!(body["error"].get("thread_id").is_none_or(Value::is_null));
    assert_eq!(name_in(&two_root, "brain"), "Brain");
    assert_eq!(name_in(&three_root, "nexo"), "Nexo");
}

#[tokio::test]
async fn a_delete_finishes_when_the_rest_of_the_folder_cannot_be_removed() {
    let fx = Fixture::new(0);
    let [(two, _), _] = fx.shared_with_two_and_three().await;
    let stuck = Stuck::in_folder(&fx.space_dir.join("agents/brain"));

    let (status, body) = fx.delete_brain().await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(stuck.0.join("note.md").is_file());
    assert!(commits(&fx.space_dir).contains("Remove agent brain"));
    // The deleted copy is no longer linked, so the others can still be saved.
    let other = format!("/api/v1/spaces/{two}/agents/brain");
    let save = json!({ "name": "Nexo" });
    let (status, body) = fx.http("PATCH", &other, Some(save)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn a_space_lets_the_agent_go_when_the_rest_of_its_folder_cannot_be_removed() {
    let fx = Fixture::new(0);
    let [(_, two_root), (three, _)] = fx.shared_with_two_and_three().await;
    let _stuck = Stuck::in_folder(&two_root.join("agents/brain"));

    let brain = format!("/api/v1/spaces/{}/agents/brain", fx.space_id);
    let save = json!({ "name": "Nexo", "space_ids": [fx.space_id, three] });
    let (status, body) = fx.http("PATCH", &brain, Some(save)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(commits(&two_root).contains("Remove shared agent brain"));
}

#[tokio::test]
async fn each_space_that_keeps_the_agent_is_named() {
    let fx = Fixture::new(0);
    let [(two, _), (three, _)] = fx.shared_with_two_and_three().await;
    fx.at_work_in(&two);
    fx.at_work_in(&three);

    let brain = format!("/api/v1/spaces/{}/agents/brain", fx.space_id);
    let save = json!({ "name": "Nexo", "space_ids": [fx.space_id] });
    let (status, body) = fx.http("PATCH", &brain, Some(save)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "agent_busy");
    assert_eq!(
        body["error"]["message"],
        "Saved here. The agent stays in Two: it is working there. \
         The agent stays in Three: it is working there. Save again later."
    );
}

#[tokio::test]
async fn a_space_that_keeps_the_agent_and_one_that_is_not_updated_are_both_named() {
    let fx = Fixture::new(0);
    let [(two, _), (three, _)] = fx.shared_with_two_and_three().await;
    fx.at_work_in(&two);
    fx.at_work_in(&three);

    let brain = format!("/api/v1/spaces/{}/agents/brain", fx.space_id);
    let save = json!({ "name": "Nexo", "space_ids": [fx.space_id, three] });
    let (status, body) = fx.http("PATCH", &brain, Some(save)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(
        body["error"]["message"],
        "Saved here. The agent stays in Two: it is working there. \
         Three is not updated: it is working there. Save again later."
    );
}
