//! The hub opens sandboxes on an arm that runs as its own program, with real Docker. It needs
//! `crabd` and the `general` template, and no account.

mod support;

use std::process::Command;
use std::time::Duration;

use polvo::arms::ConnectedArms;
use polvo::runtime::ToolsBridge;
use polvo::types::ArmId;
use rustix::process::{Pid, Signal, geteuid, kill_process};
use sandcrab_sdk::core::ProcessEvent;
use sandcrab_sdk::protocol::ProcessOpenParams;
use sandcrab_sdk::protocol::api::{
    MountMode, MountSpec, ProcessSpawnParams, SandboxCreate, SandboxInfo, SandboxListParams,
};
use sandcrab_sdk::server_client::ServerClient;
use support::arms::{Space, online};
use support::hub::{Hub, RunningArm, arm_with_sandcrab};
use tempfile::TempDir;
use tokio::time::timeout;

fn workbench() -> SandboxCreate {
    SandboxCreate {
        user: Some("1000:1000".into()),
        ttl_secs: Some(None),
        ..SandboxCreate::new("general")
    }
}

async fn create(
    arms: &ConnectedArms,
    arm: &ArmId,
    params: &SandboxCreate,
) -> Result<String, String> {
    let call = async |client: ServerClient| client.create(params).await;
    let created = arms.ask_sandcrab(arm, call).await;
    created
        .map(|sandbox| sandbox.sandbox_id)
        .map_err(|why| why.to_string())
}

/// The containers of a sandbox, also those that stopped, and its volumes.
fn left_of(sandbox: &str) -> String {
    let label = format!("label=sandcrab.sandbox_id={sandbox}");
    let list = |what: &[&str]| {
        let mut list = Command::new("docker");
        let listed = list.args(what).args(["-q", "--filter", &label]).output();
        let listed = listed.expect("run docker");
        assert!(listed.status.success(), "{listed:?}");
        String::from_utf8(listed.stdout).unwrap()
    };
    list(&["ps", "-a"]) + &list(&["volume", "ls"])
}

async fn stop(arm: &mut RunningArm) {
    let pid = Pid::from_raw(arm.child.id().unwrap() as i32).unwrap();
    kill_process(pid, Signal::TERM).unwrap();
    let ended = timeout(Duration::from_secs(60), arm.child.wait()).await;
    assert!(ended.expect("the arm goes on").unwrap().success());
}

#[tokio::test]
#[ignore = "needs Docker, crabd and the general template"]
async fn an_arm_runs_a_program_for_its_hub_and_leaves_nothing() {
    // Docker gives root to whoever may use it. The arm needs no more than that.
    assert!(!geteuid().is_root(), "run it as an ordinary user");
    let hub = Hub::start().await;
    let computer = TempDir::new().unwrap();
    let code = hub.make_code().await;
    let args = ["--hub", &hub.url, "--code", &code];
    let folder = computer.path().join("the-home-folder-of-alexandra");
    let mut arm = RunningArm::start(&mut arm_with_sandcrab(&folder, &args)).await;
    assert!(arm.said.contains("Sandcrab is ready"), "{}", arm.said);
    let (arms, id) = (
        &hub.services.arms,
        ArmId::from(hub.arms().await[0]["id"].as_str().unwrap()),
    );

    let mounts = vec![MountSpec::new("/etc", MountMode::ReadOnly)];
    let mounting = SandboxCreate {
        mounts,
        ..workbench()
    };
    let refused = create(arms, &id, &mounting).await.unwrap_err();
    assert!(refused.contains("mount not allowed"), "{refused}");
    let root = SandboxCreate {
        user: Some("0:0".into()),
        ..workbench()
    };
    let refused = create(arms, &id, &root).await.unwrap_err();
    assert!(refused.contains("has uid or gid 0"), "{refused}");

    let sandbox = create(arms, &id, &workbench()).await.unwrap();
    assert!(!left_of(&sandbox).is_empty());
    let argv = ["/bin/sh", "-c", "uname -s; id -u; id -g; id -un"].map(String::from);
    let program = ProcessSpawnParams {
        sandbox_id: sandbox.clone(),
        open: ProcessOpenParams::new(uuid::Uuid::new_v4().to_string(), argv.into()),
    };
    let running = arms.ask_sandcrab(&id, async |client| client.spawn(&program).await);
    let (_input, mut output) = running.await.unwrap();
    let mut said = Vec::new();
    while let Some(event) = output.next().await.unwrap() {
        if let ProcessEvent::Stdout(bytes) = event {
            said.extend_from_slice(&bytes);
        }
    }
    // `sshd` lets in only a user that has a name.
    let said = String::from_utf8(said).unwrap();
    assert_eq!(said, "Linux\n1000\n1000\nsandcrab\n");
    let destroyed = arms.ask_sandcrab(&id, async |client| client.destroy(&sandbox).await);
    assert!(destroyed.await.unwrap());
    assert_eq!(left_of(&sandbox), "");

    // As a service manager stops it.
    let left = create(arms, &id, &workbench()).await.unwrap();
    stop(&mut arm).await;
    assert_eq!(left_of(&left), "");
}

/// The sandboxes on the arm, with what it says of each.
async fn sandboxes(hub: &Hub, arm: &ArmId) -> Vec<SandboxInfo> {
    let all = SandboxListParams::default();
    let list = async |client: ServerClient| client.list(&all).await;
    hub.services.arms.ask_sandcrab(arm, list).await.unwrap()
}

#[tokio::test]
#[ignore = "needs Docker, crabd and the general template"]
async fn agents_open_find_lose_and_remove_workbenches() {
    let hub = Hub::start().await;
    let computer = TempDir::new().unwrap();
    let code = hub.make_code().await;
    let args = ["--hub", &hub.url, "--code", &code, "--name", "Studio"];
    let mut arm = RunningArm::start(&mut arm_with_sandcrab(computer.path(), &args)).await;
    assert!(arm.said.contains("Sandcrab is ready"), "{}", arm.said);
    let id = online(&hub).await;
    let bridge = ToolsBridge::start(&hub.services).await.unwrap();
    let (first, second) = (Space::add(&hub, "a").await, Space::add(&hub, "b").await);
    let (ours, theirs) = (
        first.turn(&bridge, "polvo").await,
        second.turn(&bridge, "polvo").await,
    );

    let opened = ours.open("Studio", "build").await;
    assert_eq!(opened["new"], true, "{opened}");
    let sandbox = sandboxes(&hub, &id).await[0].sandbox_id.clone();
    let opened = ours.open("Studio", "build").await;
    assert_eq!(opened["new"], false, "{opened}");
    let opened = theirs.open("Studio", "build").await;
    assert_eq!(opened["new"], true, "{opened}");
    assert_eq!(sandboxes(&hub, &id).await.len(), 2);

    let removed = theirs.remove("Studio", "build").await;
    assert_eq!(removed["removed"], true, "{removed}");
    let left = sandboxes(&hub, &id).await;
    assert_eq!((left.len(), &left[0].sandbox_id), (1, &sandbox));

    stop(&mut arm).await;
    assert_eq!(left_of(&sandbox), "");
    let _arm = RunningArm::start(&mut arm_with_sandcrab(computer.path(), &[])).await;
    online(&hub).await;
    let opened = ours.open("Studio", "build").await;
    assert_eq!(opened["new"], true, "{opened}");
    let sandbox = sandboxes(&hub, &id).await[0].sandbox_id.clone();
    assert!(!left_of(&sandbox).is_empty());
    let removed = ours.remove("Studio", "build").await;
    assert_eq!(removed["removed"], true, "{removed}");
    assert_eq!(left_of(&sandbox), "");
}
