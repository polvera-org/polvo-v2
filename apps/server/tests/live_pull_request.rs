//! An agent clones a repository, tests it, pushes a branch and opens a pull request. The test then
//! closes the pull request and deletes the branch. docs/dev/local.md says how to run it.

mod support;

use std::env::var;

use polvo::runtime::crab::{DEFAULT_MODEL, detect_crabd_path, detect_sandcrab_template_dirs};
use polvo::runtime::{
    CrabRuntime, CrabRuntimeConfig, RoutedRuntime, Runtime, RuntimeEvent, TurnRequest,
};
use polvo::types::RunOutcome;
use polvo::vendor::ensure_gh;
use sandcrab_agent::engine::SandboxSpawner;
use serde_json::{Value, json};
use support::Fixture;
use uuid::Uuid;

fn needed(name: &str) -> String {
    var(name).unwrap_or_else(|_| panic!("set {name}; see docs/dev/local.md"))
}

async fn open_a_pull_request(harness: &str, api_key: String, claude_login: Option<String>) {
    let repo = needed("POLVO_LIVE_REPO");
    let fx = Fixture::new(0);
    let data_dir = fx.services.data_dir.clone();
    if let Some(login) = claude_login {
        std::fs::create_dir_all(data_dir.join("oauth")).unwrap();
        std::os::unix::fs::symlink(login, data_dir.join("oauth/claude")).unwrap();
    }
    let uri = format!("/api/v1/spaces/{}/git-auth", fx.space_id);
    let account =
        json!({ "provider_host": "github.com", "token": needed("POLVO_LIVE_GITHUB_TOKEN") });
    let (status, answer) = fx.http("PUT", &uri, Some(account)).await;
    assert!(status.is_success(), "{answer}");
    ensure_gh(&data_dir).await.unwrap();
    let (templates_dir, template_pins_dir) = detect_sandcrab_template_dirs();
    let crab = CrabRuntime::new(CrabRuntimeConfig {
        data_dir,
        model: DEFAULT_MODEL.to_string(),
        crabd_path: Some(detect_crabd_path().expect("crabd")),
        templates_dir,
        template_pins_dir,
        api_key,
    })
    .unwrap()
    .with_services(fx.services.clone());

    let branch = format!("polvo-live-{harness}-{}", Uuid::new_v4().simple());
    let request = TurnRequest {
        space_id: fx.space_id.clone(),
        agent_id: "polvo".into(),
        thread_id: fx.thread_id.clone(),
        run_id: branch.as_str().into(),
        text: format!(
            "Clone https://github.com/{repo} into your home folder. Install its dependencies and run its tests. On a new branch named {branch}, add the file {branch}.md with one line, commit it and push the branch. Open a pull request with the title {branch}. Its text must hold the test command and the last line that the tests printed."
        ),
        harness_override: Some(harness.to_string()),
        ..Default::default()
    };
    let (sink, mut events) = tokio::sync::mpsc::channel(64);
    let runtime = RoutedRuntime::new(crab.clone());
    let turn = request.clone();
    tokio::spawn(async move { runtime.run_turn(turn, sink).await });
    let mut end = None;
    while let Some(event) = events.recv().await {
        if let RuntimeEvent::RunFinished { outcome, error } = event {
            end = Some((outcome, error));
        }
    }

    // Checked with the account of the space, in a sandbox like that of the agent.
    let env = crab.prepare_turn(&request).await.unwrap().env;
    let spawner = crab.sandbox_spawner(&env).await.unwrap();
    let sandbox = spawner.spawn().await.unwrap();
    let show = format!("gh pr view {branch} --repo {repo} --json title,body,files,commits");
    let shown = sandbox.bash(&show).await.unwrap();
    let owner = sandbox.bash("git config user.email").await.unwrap();
    let close = format!(
        "gh pr close {branch} --repo {repo}; gh api -X DELETE repos/{repo}/git/refs/heads/{branch}"
    );
    let closed = sandbox.bash(&close).await.unwrap();
    sandbox.destroy().await.unwrap();

    assert_eq!(end, Some((RunOutcome::Succeeded, None)));
    assert_eq!(shown.exit_code, Some(0), "{shown:?}");
    let pull_request: Value = serde_json::from_str(&shown.stdout).unwrap();
    println!("{}", pull_request["body"]);
    assert_eq!(
        pull_request["commits"][0]["authors"][0]["email"],
        owner.stdout.trim()
    );
    assert_eq!(pull_request["title"], branch.as_str());
    assert_eq!(pull_request["files"][0]["path"], format!("{branch}.md"));
    assert_ne!(pull_request["body"], "");
    assert_eq!(closed.exit_code, Some(0), "clean up {branch}: {closed:?}");
}

#[tokio::test]
#[ignore = "requires Docker, crabd, a GitHub repository and a SubQ key"]
async fn live_crab_opens_a_pull_request() {
    open_a_pull_request("crab", needed("SUBQ_API_KEY"), None).await;
}

#[tokio::test]
#[ignore = "requires Docker, crabd, a GitHub repository and a Claude login"]
async fn live_claude_code_opens_a_pull_request() {
    let login = needed("POLVO_LIVE_CLAUDE_LOGIN");
    open_a_pull_request("claude", String::new(), Some(login)).await;
}
