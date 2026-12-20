//! What an agent finds in the sandbox of its turn.

mod support;

use std::sync::Arc;

use polvo::runtime::acp::{AcpTurn, attach_run_tools, run_sandbox_turn};
use polvo::runtime::crab::{TurnEnvironment, detect_crabd_path, detect_sandcrab_template_dirs};
use polvo::runtime::turn_output::TurnOutput;
use polvo::runtime::{
    CrabRuntime, CrabRuntimeConfig, FallbackRuntime, RoutedRuntime, Runtime, RuntimeEvent,
    ToolsBridge, TurnRequest,
};
use polvo::types::RunOutcome;
use polvo::vendor::ensure_gh;
use sandcrab_agent::engine::{SandboxSpawner, TurnOutcome};
use sandcrab_sdk::{ProcessSpec, Sandbox};
use serde_json::{Value, json};
use support::Fixture;

const GIT_TOKEN: &str = "made-up-git-token";
const API_TOKEN: &str = "made-up-api-token";

fn request(fx: &Fixture, run_id: &str) -> TurnRequest {
    TurnRequest {
        space_id: fx.space_id.clone(),
        agent_id: "polvo".into(),
        thread_id: fx.thread_id.clone(),
        run_id: run_id.into(),
        text: "hello".to_string(),
        ..Default::default()
    }
}

async fn send(fx: &Fixture, method: &str, path: &str, body: Value) {
    let uri = format!("/api/v1/spaces/{}{path}", fx.space_id);
    let (status, answer) = fx.http(method, &uri, Some(body)).await;
    assert!(status.is_success(), "{method} {path}: {answer}");
}

/// Gives the agent a Git account and a service credential.
async fn add_accounts(fx: &Fixture) {
    send(
        fx,
        "PUT",
        "/git-auth",
        json!({ "provider_host": "github.com", "token": GIT_TOKEN }),
    )
    .await;
    for alias in ["my-api", "not-assigned"] {
        send(
            fx,
            "POST",
            "/credentials/services",
            json!({
                "alias": alias,
                "upstream_origin": "https://api.example.com",
                "scheme": "bearer",
                "secret": API_TOKEN,
            }),
        )
        .await;
    }
    send(
        fx,
        "PATCH",
        "/agents/polvo",
        json!({ "credential_aliases": ["my-api"] }),
    )
    .await;
}

#[tokio::test]
async fn the_prompt_names_the_accounts_of_the_agent_but_no_secret() {
    let fx = Fixture::new(0);
    let before = fx
        .live_runtime()
        .prepare_turn(&request(&fx, "one"))
        .await
        .unwrap();
    assert!(
        before
            .system_prompt
            .contains("Git and gh are not signed in")
    );
    assert!(before.system_prompt.contains("The network is on"));
    assert!(!before.system_prompt.contains("Missing in this turn"));

    add_accounts(&fx).await;
    send(&fx, "PATCH", "", json!({ "network": false })).await;
    let turn = fx
        .live_runtime()
        .prepare_turn(&request(&fx, "two"))
        .await
        .unwrap();
    let prompt = &turn.system_prompt;
    for text in [
        "/workspace/wiki, /workspace/self",
        "The network is off",
        "signed in to github.com",
        "`MY_API` is for https://api.example.com. Send `Authorization: Bearer $MY_API`.",
    ] {
        assert!(prompt.contains(text), "{text} is not in: {prompt}");
    }
    for text in [GIT_TOKEN, API_TOKEN, "NOT_ASSIGNED"] {
        assert!(!prompt.contains(text), "{text} is in the prompt");
    }
    assert!(!turn.env.variables.contains_key("NOT_ASSIGNED"));
}

#[tokio::test]
async fn the_prompt_says_which_projects_and_credentials_are_missing() {
    let fx = Fixture::new(0);
    let wanted = json!({ "projects": ["gone"], "credential_aliases": ["linear"] });
    send(&fx, "PATCH", "/agents/polvo", wanted).await;

    let turn = fx.live_runtime().prepare_turn(&request(&fx, "one")).await;

    let prompt = turn.unwrap().system_prompt;
    for text in [
        "Project 'gone' has no folder on this machine",
        "Service credential 'linear' is not bound",
    ] {
        assert!(prompt.contains(text), "{text} is not in: {prompt}");
    }
}

#[tokio::test]
async fn without_network_a_coding_agent_fails_at_once_and_says_what_to_do() {
    let fx = Fixture::new(0);
    send(
        &fx,
        "PATCH",
        "/agents/polvo",
        json!({
            "harness": "claude",
            "fallbacks": [{ "harness": "antigravity", "model": "gemini-4-neon" }],
        }),
    )
    .await;
    send(&fx, "PATCH", "", json!({ "network": false })).await;

    let runtime = FallbackRuntime::new(
        Arc::new(RoutedRuntime::new(fx.live_runtime())),
        fx.storage.clone(),
    );
    let (sink, mut events) = tokio::sync::mpsc::channel(64);
    let started = std::time::Instant::now();
    runtime.run_turn(request(&fx, "run"), sink).await;
    // A retry waits for a second.
    assert!(started.elapsed().as_millis() < 1000);
    let mut end = None;
    while let Some(event) = events.recv().await {
        if let RuntimeEvent::RunFinished { outcome, error } = event {
            end = Some((outcome, error.unwrap()));
        }
    }
    let (outcome, error) = end.unwrap();
    assert_eq!(outcome, RunOutcome::Failed);
    assert_eq!(error.code, "network_off");
    assert!(error.message.contains("Turn it on in the space settings"));
}

/// Runs a command as the agent of Crab does, and returns what it printed.
async fn bash(sandbox: &Sandbox, command: &str) -> String {
    let result = sandbox.bash(command).await.unwrap();
    assert_eq!(result.exit_code, Some(0), "{command}: {result:?}");
    result.stdout.trim().to_string()
}

async fn start(crab: &CrabRuntime, env: &TurnEnvironment) -> (impl SandboxSpawner, Sandbox) {
    let spawner = crab.sandbox_spawner(env).await.unwrap();
    let sandbox = spawner.spawn().await.unwrap();
    (spawner, sandbox)
}

#[tokio::test]
#[ignore = "requires Docker, sandcrab/ts-dev:0.1.0, crabd and the network"]
async fn live_sandbox_has_the_environment_of_the_turn() {
    let fx = Fixture::new(0);
    add_accounts(&fx).await;
    let (templates_dir, template_pins_dir) = detect_sandcrab_template_dirs();
    let mut services = fx.services.clone();
    let bridge = ToolsBridge::start(fx.storage.clone(), services.wiki_index.clone())
        .await
        .unwrap();
    services.tools_bridge = Some(bridge.clone());
    let crab = CrabRuntime::new(CrabRuntimeConfig {
        data_dir: services.data_dir.clone(),
        model: "subq/test".to_string(),
        crabd_path: Some(detect_crabd_path().expect("crabd")),
        templates_dir,
        template_pins_dir,
        api_key: String::new(),
    })
    .unwrap()
    .with_services(services.clone());

    ensure_gh(&services.data_dir).await.unwrap();

    let req = request(&fx, "one");
    let mut turn = crab.prepare_turn(&req).await.unwrap();
    let servers = attach_run_tools(Some(&services), &req, &mut turn)
        .await
        .unwrap();
    let (_spawner, sandbox) = start(&crab, &turn.env).await;

    // Variables, for the tools of Crab and for a process that starts with an empty environment.
    let shown = "echo $HOME $GH_TOKEN $MY_API $NPM_CONFIG_PREFIX && gh --version";
    let expected =
        format!("/home/sandcrab {GIT_TOKEN} {API_TOKEN} /home/sandcrab/.local\ngh version 2.108.0");
    let printed = bash(&sandbox, shown).await;
    assert!(printed.starts_with(&expected), "{printed}");
    let mut spec = ProcessSpec::new(["bash", "-c", shown]);
    for (name, value) in &turn.env.variables {
        spec = spec.env(name, value);
    }
    let output = sandbox.exec(spec).await.unwrap();
    let printed = String::from_utf8_lossy(&output.stdout);
    assert!(printed.starts_with(&expected), "{printed}");

    // Git gets the token for its host, and for no other.
    let fill = |host: &str| {
        format!(
            "printf 'protocol=https\\nhost={host}\\n\\n' | GIT_TERMINAL_PROMPT=0 git credential fill 2>&1"
        )
    };
    let filled = bash(&sandbox, &fill("github.com")).await;
    assert!(filled.contains("username=x-access-token"), "{filled}");
    assert!(
        filled.contains(&format!("password={GIT_TOKEN}")),
        "{filled}"
    );
    let other = sandbox.bash(fill("example.com")).await.unwrap();
    assert_ne!(other.exit_code, Some(0));
    assert!(!other.stdout.contains(GIT_TOKEN), "{other:?}");
    for remote in ["git@github.com:o/r.git", "ssh://git@github.com/o/r.git"] {
        let url = bash(&sandbox, &format!("git ls-remote --get-url {remote}")).await;
        assert_eq!(url, "https://github.com/o/r.git");
    }

    // The tools of Polvo answer over the forward, started the way a harness starts them.
    let server = &servers[0];
    let mut command = "printf '%s\\n' '{\"id\":1,\"method\":\"initialize\"}' '{\"id\":2,\"method\":\"tools/list\"}' | env".to_string();
    for variable in server["env"].as_array().unwrap() {
        command += &format!(
            " {}={}",
            variable["name"].as_str().unwrap(),
            variable["value"].as_str().unwrap()
        );
    }
    command += &format!(
        " {} {}",
        server["command"].as_str().unwrap(),
        server["args"][0].as_str().unwrap()
    );
    let answers = bash(&sandbox, &command).await;
    let listed: Value = serde_json::from_str(answers.lines().nth(1).unwrap()).unwrap();
    let names: Vec<_> = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"wiki_search"), "{names:?}");

    // The network is on, /tmp runs programs, and the limits are the ones of Polvo.
    bash(
        &sandbox,
        "curl -fsS --max-time 20 -o /dev/null https://registry.npmjs.org/",
    )
    .await;
    let ran = bash(
        &sandbox,
        "printf '#!/bin/sh\\necho ran' > /tmp/x && chmod +x /tmp/x && /tmp/x",
    )
    .await;
    assert_eq!(ran, "ran");
    let memory = bash(&sandbox, "cat /sys/fs/cgroup/memory.max").await;
    assert_eq!(memory, (4096_u64 * 1024 * 1024).to_string());
    bash(
        &sandbox,
        "npm install -g semver@7.7.2 && echo kept > ~/note",
    )
    .await;
    sandbox.destroy().await.unwrap();

    // A later turn, without network, has the same home and nothing else of the first sandbox.
    send(&fx, "PATCH", "", json!({ "network": false })).await;
    let turn = crab.prepare_turn(&request(&fx, "two")).await.unwrap();
    let (_spawner, sandbox) = start(&crab, &turn.env).await;
    assert_eq!(
        bash(&sandbox, "cat ~/note && semver 1.2.3").await,
        "kept\n1.2.3"
    );
    bash(&sandbox, "test ! -e /tmp/x && gh --version").await;
    let offline = sandbox
        .bash("curl -sS --max-time 5 https://registry.npmjs.org/")
        .await
        .unwrap();
    assert_ne!(offline.exit_code, Some(0));

    // A coding agent works in the sandbox: one that has no model.
    let agent = ["python3", "-c", include_str!("fixtures/fake_acp.py")].map(String::from);
    let req = request(&fx, "agent");
    for (text, expected) in [
        ("use tools", Ok(TurnOutcome::Done)),
        ("crash", Err("boom: no space left")),
    ] {
        let acp_turn = AcpTurn {
            cwd: &turn.env.default_cwd,
            system_prompt: "system",
            text,
            text_with_history: text,
            resume_session: None,
            model: "test",
            mcp_servers: &json!([]),
        };
        let (sink, _events) = tokio::sync::mpsc::channel(64);
        let mut output = TurnOutput::new(&req, "claude", "test", &sink);
        let (_cancel, mut never) = tokio::sync::watch::channel(false);
        let variables = &turn.env.variables;
        let ended = run_sandbox_turn(
            &sandbox,
            &agent,
            variables,
            &acp_turn,
            &mut never,
            &mut output,
        )
        .await;
        match (ended, expected) {
            (Ok(outcome), Ok(expected)) => assert_eq!(outcome, expected),
            (Err(error), Err(end)) => assert!(format!("{error:#}").ends_with(end), "{error:#}"),
            (ended, _) => panic!("{text}: {ended:?}"),
        }
    }
    sandbox.destroy().await.unwrap();
}
