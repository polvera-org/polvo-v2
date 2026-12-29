//! An agent is deleted only when no turn of it runs: the files of a turn are saved when it ends,
//! into the folder of its agent.

mod support;

use http::StatusCode;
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
    let mut spaces = Vec::new();
    for title in ["Two", "Three"] {
        let root = fx.tmp.path().join(title);
        let body = json!({ "root_path": root, "name": title });
        let (status, space) = fx.http("POST", "/api/v1/spaces", Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{space}");
        spaces.push((space["id"].as_str().unwrap().to_string(), root));
    }
    let [(two, two_root), (three, three_root)] = spaces.try_into().unwrap();
    fx.add_agent("brain", "Brain");
    let brain = format!("/api/v1/spaces/{}/agents/brain", fx.space_id);
    // One at a time: Two is the first to hear of a change.
    for ids in [vec![&two], vec![&two, &three]] {
        let ids: Vec<&str> = std::iter::once(fx.space_id.as_str())
            .chain(ids.into_iter().map(String::as_str))
            .collect();
        let share = json!({ "space_ids": ids });
        let (status, body) = fx.http("PATCH", &brain, Some(share)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let name_in = |root: &std::path::Path, agent: &str| {
        let yaml = std::fs::read_to_string(root.join("agents").join(agent).join("agent.yaml"));
        let yaml: serde_yaml::Value = serde_yaml::from_str(&yaml.unwrap()).unwrap();
        yaml["name"].as_str().unwrap().to_string()
    };
    let two_id = two.as_str().into();
    let chat = (fx.storage)
        .create_thread(&two_id, &"brain".into(), "Plans")
        .unwrap();
    fx.storage
        .enqueue_send(&two_id, "owner", &"r1".into(), &chat.id, "Go", "hash")
        .unwrap();

    let save = json!({ "name": "Nexo", "space_ids": [fx.space_id, three] });
    let (status, body) = fx.http("PATCH", &brain, Some(save)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "agent_busy");
    assert_eq!(
        body["error"]["message"],
        "Saved here, but the agent stays in Two: it is working there. \
         Save again when it is done."
    );
    assert!(body["error"].get("thread_id").is_none_or(Value::is_null));
    assert_eq!(name_in(&two_root, "brain"), "Brain");
    assert_eq!(name_in(&three_root, "nexo"), "Nexo");
}
