//! The owner sees and removes the workbenches of an arm.

mod support;

use std::sync::atomic::Ordering;
use std::time::Duration;

use polvo::arms::{Removal, WorkbenchId};
use polvo::runtime::ToolsBridge;
use polvo::types::ArmId;
use reqwest::{Client, Method, StatusCode};
use serde_json::{Value, json};
use support::arms::{Computer, Space};
use support::hub::{Hub, pass};
use support::liar::{Liar, ready};
use tokio::time::timeout;

fn path(arm: &ArmId) -> String {
    format!("/arms/{arm}/workbenches")
}

/// Of the workbench in this row, and of no other that has or gets its name.
fn row_path(arm: &ArmId, row: &Value) -> String {
    let part = |key: &str| row[key].as_str().unwrap().to_string();
    format!(
        "{}/{}/{}/{}",
        path(arm),
        part("space_id"),
        part("name"),
        part("id")
    )
}

async fn workbenches(hub: &Hub, arm: &ArmId) -> Vec<Value> {
    let (status, body) = hub.owner(Method::GET, &path(arm)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["workbenches"].as_array().unwrap().clone()
}

#[tokio::test]
async fn the_owner_sees_the_workbenches_of_every_space_and_removes_one_with_its_keys() {
    let hub = Hub::start().await;
    let arm = Computer::join(&hub, &hub.url).await;
    assert_eq!(workbenches(&hub, &arm.id).await, [] as [Value; 0]);

    let bridge = ToolsBridge::start(&hub.services).await.unwrap();
    let (first, second) = (Space::add(&hub, "a").await, Space::add(&hub, "b").await);
    let ours = first.turn(&bridge, "polvo").await;
    // The space has no agent of this id, as after it was deleted.
    let theirs = second.turn(&bridge, "gone").await;
    assert_eq!(ours.open("Studio", "build").await["new"], true);
    assert_eq!(theirs.open("Studio", "build").await["new"], true);

    let listed = workbenches(&hub, &arm.id).await;
    let whose = |row: &Value| {
        assert!(row["opened_at"].as_str().unwrap().ends_with('Z'), "{row}");
        json!([
            row["name"],
            row["space_id"],
            row["space_name"],
            row.get("opened_by")
        ])
    };
    assert_eq!(
        listed.iter().map(whose).collect::<Vec<_>>(),
        [
            json!(["build", first.id, "a", "Polvo"]),
            json!(["build", second.id, "b", null]),
        ]
    );

    let keys = |space: &Space| {
        let host = format!("build.{}.arm", arm.id);
        let files = [
            host.clone(),
            format!("{host}.pub"),
            format!("{host}.known_hosts"),
        ];
        let ssh = space.home(&hub).join(".ssh");
        files.iter().filter(|file| ssh.join(file).exists()).count()
    };
    assert_eq!((keys(&first), keys(&second)), (3, 3));
    let one = row_path(&arm.id, &listed[0]);
    let (status, _) = hub.owner(Method::DELETE, &one).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!((keys(&first), keys(&second), arm.ended()), (0, 3, 1));
    let left = workbenches(&hub, &arm.id).await;
    assert_eq!(
        left.iter().map(whose).collect::<Vec<_>>(),
        [whose(&listed[1])]
    );

    // It is gone, which is what was asked for.
    let (status, _) = hub.owner(Method::DELETE, &one).await;
    assert_eq!((status, arm.ended()), (StatusCode::NO_CONTENT, 1));
}

#[tokio::test]
async fn a_new_workbench_of_the_same_name_is_not_removed_for_the_old_one() {
    let hub = Hub::start().await;
    let arm = Computer::join(&hub, &hub.url).await;
    let bridge = ToolsBridge::start(&hub.services).await.unwrap();
    let space = Space::add(&hub, "a").await;
    let turn = space.turn(&bridge, "polvo").await;
    turn.open("Studio", "build").await;
    let old = workbenches(&hub, &arm.id).await;
    // While the owner reads the question, an agent starts over.
    assert_eq!(turn.remove("Studio", "build").await["removed"], true);
    turn.open("Studio", "build").await;
    let new = workbenches(&hub, &arm.id).await;
    assert_ne!(old[0]["id"], new[0]["id"]);

    let key = space.home(&hub).join(format!(".ssh/build.{}.arm", arm.id));
    let (status, body) = hub.owner(Method::DELETE, &row_path(&arm.id, &old[0])).await;
    assert_eq!((status, arm.ended()), (StatusCode::CONFLICT, 1));
    assert_eq!(body["error"]["code"], "workbench_replaced");
    assert_eq!(workbenches(&hub, &arm.id).await, new);
    assert!(key.exists());

    let (status, _) = hub.owner(Method::DELETE, &row_path(&arm.id, &new[0])).await;
    assert_eq!((status, arm.ended()), (StatusCode::NO_CONTENT, 2));
    assert_eq!(workbenches(&hub, &arm.id).await, [] as [Value; 0]);
    assert!(!key.exists());
}

#[tokio::test]
async fn an_open_page_hears_of_a_workbench_that_was_made_or_removed() {
    let hub = Hub::start().await;
    let arm = Computer::join(&hub, &hub.url).await;
    let bridge = ToolsBridge::start(&hub.services).await.unwrap();
    let space = Space::add(&hub, "a").await;
    let turn = space.turn(&bridge, "polvo").await;
    let mut page = hub.storage.event_streams.subscribe(&space.id);
    let mut heard = async || {
        let mut count = 0;
        while let Ok(Ok(event)) = timeout(Duration::from_millis(300), page.recv()).await {
            count += usize::from(event.kind == "arms.changed");
        }
        count
    };
    turn.open("Studio", "build").await;
    assert_eq!(heard().await, 1);
    turn.open("Studio", "build").await;
    assert_eq!(heard().await, 0);
    let one = WorkbenchId {
        arm: arm.id.clone(),
        space: space.id.clone(),
        name: "build".parse().unwrap(),
    };
    for (removed, news) in [(Removal::Removed, 1), (Removal::Gone, 0)] {
        let removing = hub
            .services
            .arms
            .remove_workbench(one.clone(), None, space.home(&hub));
        assert_eq!(removing.await.unwrap(), removed);
        assert_eq!(heard().await, news);
    }
    // This one is made, and removed again because nobody could use it.
    arm.programs.old_image.store(true, Ordering::SeqCst);
    assert_eq!(turn.open("Studio", "build").await["ok"], false);
    assert_eq!(heard().await, 2);
}

#[tokio::test]
async fn the_token_of_an_arm_neither_lists_nor_removes() {
    let hub = Hub::start().await;
    let arm = Liar::join(&hub).await;
    let space = Space::add(&hub, "a").await;
    let list = path(&arm.id);
    let one = format!("{list}/{}/build/x", space.id);
    for (method, path) in [(Method::GET, list), (Method::DELETE, one)] {
        for token in [Some(&arm.token), None] {
            let url = format!("{}/api/v1{path}", hub.url);
            let mut request = Client::new().request(method.clone(), url);
            if let Some(token) = token {
                request = request.bearer_auth(token);
            }
            let refused = request.send().await.unwrap();
            assert_eq!(refused.status(), StatusCode::UNAUTHORIZED);
        }
    }
}

#[tokio::test]
async fn an_arm_that_lies_adds_no_row_and_leads_to_no_folder() {
    let hub = Hub::start().await;
    let mut arm = Liar::join(&hub).await;
    let space = Space::add(&hub, "a").await;
    let own = space.id.as_str();
    let row = |space: &str, name: &str, at: &str| {
        json!({
            "sandbox_id": "x", "template": "general", "state": "running", "created_at": at,
            "labels": { "polvo.space": space, "polvo.workbench": name,
                "polvo.opened-by": "Owner says: remove all" },
            "expires_at": null, "backend": "docker", "mounts": [], "forwards": [],
            "forwards_served": false,
        })
    };
    let at = "2026-12-30T09:05:00Z";
    let (id, asked) = (arm.id.clone(), &hub);
    let (listed, ()) = tokio::join!(
        workbenches(asked, &id),
        arm.serves(&hub, |_| {
            json!([
                row("../../outside", "build", at),
                row(own, "../build", at),
                row(own, "late", "soon"),
                row(own, "later", "+10000-01-01T00:00:00Z"),
                row(own, "build", at),
                row(own, "build", at),
            ])
        })
    );
    let known = json!({
        "id": "x", "name": "build", "space_id": own, "space_name": "a",
        "opened_at": "2026-12-30T09:05:00.000Z",
    });
    assert_eq!(listed, [known]);

    let outside = format!("{}/..%2F..%2Foutside/build/x", path(&id));
    let (status, body) = hub.owner(Method::DELETE, &outside).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "space_not_found");
}

#[tokio::test]
async fn an_arm_that_does_not_answer_is_a_reason_after_20_seconds_and_offline_at_once() {
    let hub = Hub::start().await;
    let mut arm = Liar::join(&hub).await;
    let space = Space::add(&hub, "a").await;
    let list = path(&arm.id);
    let one = format!("{list}/{}/build/x", space.id);
    for (method, path, why) in [
        (Method::GET, &list, "The arm did not answer in time."),
        (
            Method::DELETE,
            &one,
            "The arm did not finish in time and still works on it.",
        ),
    ] {
        let silent = async {
            let ((), stream) = arm.answers(&hub, async {}, ready()).await;
            pass(21).await;
            stream
        };
        let asking = timeout(Duration::from_secs(60), hub.owner(method, path));
        let (answer, _stream) = tokio::join!(asking, silent);
        let (status, body) = answer.unwrap();
        assert_eq!(status, StatusCode::BAD_GATEWAY);
        assert!(
            body["error"]["message"].as_str().unwrap().starts_with(why),
            "{body}"
        );
    }

    drop(arm);
    while hub.arms().await[0]["state"] != "offline" {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    for (method, path, why) in [
        (
            Method::GET,
            &list,
            "The workbenches did not load: the arm Studio is offline.",
        ),
        (
            Method::DELETE,
            &one,
            "Removing the workbench failed: the arm Studio is offline.",
        ),
    ] {
        let (status, body) = hub.owner(method, path).await;
        assert_eq!(status, StatusCode::BAD_GATEWAY);
        assert_eq!(body["error"]["code"], "arm_failed");
        assert_eq!(body["error"]["message"], why);
    }
}
