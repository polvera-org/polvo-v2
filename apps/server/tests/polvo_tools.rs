mod support;

use std::collections::HashMap;

use polvo::runtime::{ToolsBridge, TurnRequest};
use serde_json::{Value, json};
use support::Fixture;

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

/// An input with the required fields of a schema.
fn input_for(schema: &Value, values: &HashMap<&str, Value>) -> Value {
    let properties = schema["properties"].as_object().unwrap();
    let required = schema["required"].as_array().cloned().unwrap_or_default();
    let mut input = json!({});
    for (name, property) in properties {
        if !required.contains(&json!(name)) {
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
    let fx = Fixture::new(60_000);
    let bridge = ToolsBridge::start(&fx.services).await.unwrap();
    // The turns go on until the end of the test.
    let (_stop, stopped) = tokio::sync::watch::channel(false);
    let tools_of = async |agent: &str| {
        let turn = TurnRequest {
            space_id: fx.space_id.clone(),
            agent_id: agent.into(),
            thread_id: fx.thread_id.clone(),
            run_id: "run".into(),
            delegate: Some(fx.turns.delegate()),
            start_workflow: Some(fx.turns.start_workflow()),
            ..Default::default()
        };
        let handle = bridge
            .mint(&turn, fx.space_dir.clone(), stopped.clone())
            .await;
        Tools {
            url: format!("http://127.0.0.1:{}/{handle}", bridge.port()),
            http: reqwest::Client::new(),
        }
    };

    let tools = tools_of("polvo").await;
    let mut schemas = tools.list().await;
    // `run_workflow` runs a saved file, here under the name that `create_agent` gets too.
    let workflows = fx.space_dir.join("workflows");
    std::fs::create_dir_all(&workflows).unwrap();
    let one_step = "steps:\n  - id: a\n    type: agent_turn\n    with: { agent: ada, task: x }\n";
    std::fs::write(workflows.join("Ada.yaml"), one_step).unwrap();
    let values = HashMap::from([("name", json!("Ada")), ("agent", json!("ada"))]);
    for name in [
        "wiki_search",
        "create_agent",
        "delegate_task",
        "run_workflow",
        "run_action",
    ] {
        let schema = schemas.remove(name).unwrap();
        let input = input_for(&schema, &values);
        let result = tools.call(name, input.clone()).await;
        assert_eq!(result["is_error"], false, "{name} {input}: {result}");
    }
    // These need an arm: `tests/workbenches.rs` has one.
    for name in ["open_workbench", "remove_workbench"] {
        let input = input_for(&schemas.remove(name).unwrap(), &HashMap::new());
        let refused = tools.call(name, input).await;
        let why = refused["output"]["message"].as_str().unwrap();
        assert_eq!(why, "The hub has no arm of this name.");
    }
    assert!(schemas.is_empty(), "not called: {schemas:?}");

    let worker = tools_of("ada").await;
    let mut listed: Vec<String> = worker.list().await.into_keys().collect();
    listed.sort();
    assert_eq!(
        listed,
        [
            "open_workbench",
            "remove_workbench",
            "run_action",
            "wiki_search"
        ]
    );
    let refused = worker.call("create_agent", json!({ "name": "Milo" })).await;
    assert_eq!(refused["output"]["error"], "main_agent_required");
    assert!(!fx.space_dir.join("agents/milo").exists());

    let unknown = tools.call("write_memory", json!({ "content": "x" })).await;
    assert_eq!(unknown["is_error"], true);
    assert_eq!(unknown["output"]["error"], "unknown_tool");
}
