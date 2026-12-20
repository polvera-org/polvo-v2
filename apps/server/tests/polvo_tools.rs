use std::collections::HashMap;
use std::sync::Arc;

use polvo::events::EventHub;
use polvo::plans::TURN_HOOKS;
use polvo::runtime::{ScriptedRuntime, ToolsBridge, TurnRequest};
use polvo::spaces::schema::bootstrap_space;
use polvo::storage::Storage;
use polvo::turns::Turns;
use polvo::wiki::WikiIndexManager;
use serde_json::{Value, json};
use tempfile::TempDir;

struct Tools {
    url: String,
    http: reqwest::Client,
}

impl Tools {
    async fn list(&self) -> HashMap<String, Value> {
        let url = format!("{}/tools", self.url);
        let body: Value = self
            .http
            .get(url)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        body["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| {
                let name = tool["name"].as_str().unwrap().to_string();
                (name, tool["input_schema"].clone())
            })
            .collect()
    }

    async fn call(&self, name: &str, arguments: Value) -> Value {
        let url = format!("{}/call", self.url);
        let body = json!({ "name": name, "arguments": arguments });
        let sent = self.http.post(url).json(&body).send().await.unwrap();
        sent.json().await.unwrap()
    }
}

/// An input with the required fields of a schema, and `nodes` where it is optional.
fn input_for(schema: &Value, values: &HashMap<&str, Value>) -> Value {
    let properties = schema["properties"].as_object().unwrap();
    let required = schema["required"].as_array().cloned().unwrap_or_default();
    let mut input = json!({});
    for (name, property) in properties {
        if !required.contains(&json!(name)) && name != "nodes" {
            continue;
        }
        input[name] = match property["type"].as_str().unwrap() {
            "array" => json!([input_for(&property["items"], values)]),
            kind => {
                let value = values.get(name.as_str()).cloned();
                value.unwrap_or_else(|| match kind {
                    "string" => property["enum"].get(0).cloned().unwrap_or(json!("text")),
                    other => panic!("no value for {name}, a required {other}"),
                })
            }
        };
    }
    input
}

#[tokio::test]
async fn every_tool_works_with_an_input_made_from_its_own_schema() {
    let tmp = TempDir::new().unwrap();
    let space = tmp.path().join("space");
    bootstrap_space(&space, "Tools").unwrap();
    let storage = Storage::open(&tmp.path().join("db.sqlite3")).unwrap();
    let (rec, _) = storage
        .register_or_open_space(&space.to_string_lossy(), "t", "Tools", "polvo", "m")
        .unwrap();
    let thread = storage.create_thread(&rec.id, "polvo", "Chat").unwrap().id;
    // The nodes are still running when the plan is revised.
    let runtime = Arc::new(ScriptedRuntime::new(60_000));
    let turns = Turns::new(storage.clone(), EventHub::new(), runtime, TURN_HOOKS);
    let wiki = WikiIndexManager::new(tmp.path().join("wiki-index"));
    let bridge = ToolsBridge::start(storage, wiki).await.unwrap();
    let tools_of = async |agent: &str| {
        let turn = TurnRequest {
            space_id: rec.id.clone(),
            agent_id: agent.to_string(),
            thread_id: thread.clone(),
            run_id: "run".to_string(),
            plans: Some(turns.plan_caller()),
            ..Default::default()
        };
        let handle = bridge.mint(&turn, space.clone()).await;
        Tools {
            url: format!("{}/{handle}", bridge.host_base_url()),
            http: reqwest::Client::new(),
        }
    };

    let tools = tools_of("polvo").await;
    let mut schemas = tools.list().await;
    let mut values = HashMap::from([("name", json!("Ada")), ("agent", json!("ada"))]);
    for name in [
        "wiki_search",
        "create_agent",
        "delegate_task",
        "submit_plan",
        "revise_plan",
    ] {
        let schema = schemas.remove(name).unwrap();
        let input = input_for(&schema, &values);
        let result = tools.call(name, input.clone()).await;
        assert_eq!(result["is_error"], false, "{name} {input}: {result}");
        for key in ["plan_run_id", "graph_revision"] {
            values.insert(key, result["output"][key].clone());
        }
    }
    assert!(schemas.is_empty(), "not called: {schemas:?}");

    let worker = tools_of("ada").await;
    assert_eq!(
        worker.list().await.into_keys().collect::<Vec<_>>(),
        ["wiki_search"]
    );
    let refused = worker.call("create_agent", json!({ "name": "Milo" })).await;
    assert_eq!(refused["output"]["error"], "main_agent_required");
    assert!(!space.join("agents/milo").exists());

    let unknown = tools.call("write_memory", json!({ "content": "x" })).await;
    assert_eq!(unknown["is_error"], true);
    assert_eq!(unknown["output"]["error"], "unknown_tool");
}
