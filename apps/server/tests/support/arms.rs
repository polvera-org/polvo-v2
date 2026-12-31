//! An arm in the process of the test, and an agent's turn that uses workbenches.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Result;
use polvo::arms::{ArmEnd, VERSION, run_arm_as};
use polvo::config::ArmConfig;
use polvo::runtime::{CrabRuntime, CrabRuntimeConfig, ToolsBridge, TurnRequest};
use polvo::sandbox::AnsweredPort;
use polvo::storage::{NewMessage, payload_hash};
use polvo::types::{AgentId, ArmId, MessageRole, OutsideSource, SpaceId, ThreadId};
use reqwest::{Client, Method};
use sandcrab_core::testing::{FakeBackend, FakeEvent};
use sandcrab_sdk::Sandcrab;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::sleep;

use super::hub::Hub;
use super::programs::Programs;

pub const TEMPLATE: &str = "[template]
name = \"general\"
version = \"0.1.0\"
image = \"sandcrab/general:0.1.0\"
[resources]
vcpu = 1
memory_mb = 512
disk_mb = 2048
";

pub fn write_template(templates: &Path) {
    let template = templates.join("general");
    std::fs::create_dir_all(&template).unwrap();
    std::fs::write(template.join("Dockerfile"), "FROM scratch\n").unwrap();
    std::fs::write(template.join("sandcrab.toml"), TEMPLATE).unwrap();
}

/// A computer that is an arm of the hub, in this process.
pub struct Computer {
    pub id: ArmId,
    pub sandboxes: FakeBackend,
    pub programs: Programs,
    pub program: JoinHandle<Result<ArmEnd>>,
    pub folder: TempDir,
}

impl Computer {
    pub async fn join(hub: &Hub, url: &str) -> Self {
        let folder = TempDir::new().unwrap();
        let templates = folder.path().join("templates");
        write_template(&templates);
        let config = ArmConfig {
            command: None,
            hub: Some(url.parse().unwrap()),
            code: Some(hub.make_code().await),
            name: Some("Studio".into()),
            data_dir: Some(folder.path().to_path_buf()),
        };
        let sandboxes = FakeBackend::shared_kernel();
        let programs = Programs::new(sandboxes.clone(), &folder.path().join("workbenches"));
        std::fs::create_dir(folder.path().join("workbenches")).unwrap();
        let backend = programs.clone();
        let program = tokio::spawn(run_arm_as(config, VERSION, move |_| {
            Ok(Sandcrab::builder()
                .backend(backend)
                .templates_dir(templates))
        }));
        let id = online(hub).await;
        Self {
            id,
            sandboxes,
            programs,
            program,
            folder,
        }
    }

    pub fn started(&self) -> usize {
        let events = self.sandboxes.events().into_iter();
        events
            .filter(|e| matches!(e, FakeEvent::Spawned(_)))
            .count()
    }

    pub fn ended(&self) -> usize {
        let events = self.sandboxes.events().into_iter();
        events
            .filter(|e| matches!(e, FakeEvent::Destroyed(_)))
            .count()
    }
}

/// Waits until the only arm of the hub is online.
pub async fn online(hub: &Hub) -> ArmId {
    for _ in 0..1000 {
        if let Some(arm) = hub.arms().await.first()
            && arm["state"] == "online"
        {
            return arm["id"].as_str().unwrap().into();
        }
        sleep(Duration::from_millis(10)).await;
    }
    panic!("the arm did not come online");
}

/// A new space of the hub, with a chat of its main agent.
pub struct Space {
    pub id: SpaceId,
    pub chat: ThreadId,
    root: PathBuf,
}

impl Space {
    pub async fn add(hub: &Hub, name: &str) -> Self {
        let root = hub.data.path().join("spaces").join(name);
        let body = json!({ "root_path": root, "name": name });
        let (_, added) = hub.owner_sends(Method::POST, "/spaces", Some(body)).await;
        let id = SpaceId::from(added["id"].as_str().unwrap());
        let chat = (hub.storage).create_thread(&id, &"polvo".into(), "Chat");
        Self {
            id,
            chat: chat.unwrap().id,
            root,
        }
    }

    /// The home that the sandboxes of this space share.
    pub fn home(&self, hub: &Hub) -> PathBuf {
        hub.data.path().join("homes").join(self.id.as_str())
    }

    /// The port to the workbenches, if a turn of this space's chat gets one now.
    pub async fn ssh_port(&self, hub: &Hub, agent: &str) -> Option<AnsweredPort> {
        let turn = TurnRequest {
            space_id: self.id.clone(),
            agent_id: AgentId::from(agent),
            thread_id: self.chat.clone(),
            run_id: "run".into(),
            ..Default::default()
        };
        let config = CrabRuntimeConfig {
            data_dir: hub.data.path().to_path_buf(),
            model: "subq/test".to_string(),
            sandcrab: Default::default(),
            api_key: "test".to_string(),
        };
        let crab = CrabRuntime::new(config).unwrap();
        let crab = crab.with_services(hub.services.clone());
        let prepared = crab.prepare_turn(&turn).await.unwrap();
        prepared.env.sandbox.answered_port
    }

    /// Someone outside Polvo writes in the chat.
    pub fn hear_from_outside(&self, hub: &Hub) {
        let source = OutsideSource {
            service: "slack".parse().unwrap(),
            sender: "U123".to_string(),
        };
        let message = NewMessage {
            role: MessageRole::Outside,
            from_thread_id: None,
            step_outcome: None,
            delegated_by: None,
            source: Some(&source),
            posted_as: None,
            text: "Hello",
        };
        let (key, hash) = ("event-1".into(), payload_hash(&message.text));
        let storage = &hub.storage;
        let queued = storage.enqueue(&self.id, "extension", &key, &self.chat, message, &hash);
        queued.unwrap();
    }

    /// A turn of an agent in this space. Its tools are called as Claude Code calls them.
    pub async fn turn(&self, bridge: &ToolsBridge, agent: &str) -> Turn {
        let turn = TurnRequest {
            space_id: self.id.clone(),
            agent_id: AgentId::from(agent),
            thread_id: self.chat.clone(),
            run_id: "run".into(),
            ..Default::default()
        };
        let (stop, stopped) = watch::channel(false);
        let handle = bridge.mint(&turn, self.root.clone(), stopped).await;
        Turn {
            url: format!("http://127.0.0.1:{}/{handle}/call", bridge.port()),
            stop,
        }
    }
}

/// It goes on until this is dropped.
pub struct Turn {
    url: String,
    pub stop: watch::Sender<bool>,
}

impl Turn {
    pub async fn call(&self, tool: &str, arguments: Value) -> Value {
        let body = json!({ "name": tool, "arguments": arguments });
        let sent = Client::new().post(&self.url).json(&body).send().await;
        sent.unwrap().json::<Value>().await.unwrap()["output"].take()
    }

    pub async fn open(&self, arm: &str, name: &str) -> Value {
        let input = json!({ "arm": arm, "name": name });
        self.call("open_workbench", input).await
    }

    pub async fn remove(&self, arm: &str, name: &str) -> Value {
        let input = json!({ "arm": arm, "name": name });
        self.call("remove_workbench", input).await
    }
}
