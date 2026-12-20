//! Agents use a Git worktree only when they change code in one project at the same time.
//! docs/dev/local.md says how to run it.

mod support;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use polvo::plans::{TURN_HOOKS, dispatch_plan};
use polvo::runtime::crab::{DEFAULT_MODEL, detect_crabd_path, detect_sandcrab_template_dirs};
use polvo::runtime::{CrabRuntime, CrabRuntimeConfig, RoutedRuntime};
use polvo::spaces::git::git_run;
use polvo::turns::Turns;
use polvo::types::{DispatchPlanRequest, PlanState, RunState};
use serde_json::json;
use support::{Fixture, node, plan, wait_until};

const CODE: &str = "export function one() {\n  return 1;\n}\n";

/// A space with a project that every agent of the test has, and the live runtime.
async fn start(agents: &[&str]) -> (Fixture, Turns, PathBuf) {
    let fx = Fixture::new(0);
    let (templates_dir, template_pins_dir) = detect_sandcrab_template_dirs();
    let crab = CrabRuntime::new(CrabRuntimeConfig {
        data_dir: fx.services.data_dir.clone(),
        model: DEFAULT_MODEL.to_string(),
        crabd_path: Some(detect_crabd_path().expect("crabd")),
        templates_dir,
        template_pins_dir,
        api_key: std::env::var("SUBQ_API_KEY").expect("set SUBQ_API_KEY; see docs/dev/local.md"),
    })
    .unwrap()
    .with_services(fx.services.clone());
    let turns = Turns::new(
        fx.storage.clone(),
        fx.services.hub.clone(),
        Arc::new(RoutedRuntime::new(crab)),
        TURN_HOOKS,
    );

    let app = fx.tmp.path().join("app");
    std::fs::create_dir(&app).unwrap();
    std::fs::write(app.join("numbers.mjs"), CODE).unwrap();
    let space = format!("/api/v1/spaces/{}", fx.space_id);
    // Polvo makes the first commit.
    let attach = json!({ "local_path": app });
    let (status, body) = fx
        .http("POST", &format!("{space}/projects"), Some(attach))
        .await;
    assert!(status.is_success(), "{body}");
    for agent in agents {
        if *agent != "polvo" {
            fx.add_agent(agent, agent);
        }
        let uri = format!("{space}/agents/{agent}");
        let projects = json!({ "projects": ["app"] });
        let (status, body) = fx.http("PATCH", &uri, Some(projects)).await;
        assert!(status.is_success(), "{body}");
    }
    (fx, turns, app)
}

/// Waits until no agent works, and returns the worktrees that were there in the meantime.
async fn worktrees_until_done(fx: &Fixture, app: &Path) -> BTreeSet<String> {
    let start = Instant::now();
    let mut seen = BTreeSet::new();
    while !fx.storage.active_agents(&fx.space_id).unwrap().is_empty() {
        assert!(start.elapsed() < Duration::from_secs(900), "too slow");
        for entry in std::fs::read_dir(app.join(".worktrees"))
            .into_iter()
            .flatten()
        {
            seen.insert(entry.unwrap().file_name().to_string_lossy().to_string());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    seen
}

#[tokio::test]
#[ignore = "requires Docker, crabd and a SubQ key"]
async fn live_parallel_plan_steps_work_in_worktrees_and_merge_them() {
    let (fx, turns, app) = start(&["ada", "ben"]).await;
    let step = |id: &str, agent: &str, value: u8| {
        let task = format!(
            "In the project app, add an exported function {id}() that returns {value} to numbers.mjs. Put its test in {id}.test.mjs, run it with node --test and commit."
        );
        node(id, agent, &task, &[])
    };
    let request = DispatchPlanRequest {
        parent_thread_id: None,
        ..plan(
            &fx,
            "live",
            vec![step("two", "ada", 2), step("three", "ben", 3)],
        )
    };
    let run = dispatch_plan(
        &turns,
        &fx.space_id,
        &fx.space_dir,
        &"polvo".into(),
        &request,
    )
    .unwrap();

    let seen = worktrees_until_done(&fx, &app).await;

    let status = || fx.snapshot(&run.plan_run_id).status;
    wait_until(Duration::from_secs(5), || status() != PlanState::Running).await;
    assert_eq!(status(), PlanState::Succeeded);
    assert_eq!(seen.len(), 2, "{seen:?}");
    let git = |args: &[&str]| git_run(&app, args).unwrap();
    println!("{}", git(&["log", "--graph", "--oneline"]));
    let code = git(&["show", "main:numbers.mjs"]);
    for name in ["one", "two", "three"] {
        assert!(code.contains(&format!("function {name}(")), "{code}");
    }
    assert_eq!(git(&["status", "--porcelain"]), "");
    assert_eq!(git(&["worktree", "list"]).lines().count(), 1);
    assert_eq!(git(&["branch", "--list"]).trim(), "* main");
}

#[tokio::test]
#[ignore = "requires Docker, crabd and a SubQ key"]
async fn live_simple_chat_edits_the_folder_without_a_worktree() {
    let (fx, turns, app) = start(&["polvo"]).await;
    let text = "In numbers.mjs of the project app, make one() return 11.";
    let queued = fx
        .storage
        .enqueue_send(
            &fx.space_id,
            "owner",
            &"chat".into(),
            &fx.thread_id,
            text,
            "chat",
        )
        .unwrap();
    turns.start(&fx.space_id, &fx.thread_id, text.to_string(), queued);

    let seen = worktrees_until_done(&fx, &app).await;

    let thread = fx.storage.get_thread_snapshot(&fx.space_id, &fx.thread_id);
    assert_eq!(thread.unwrap().runs[0].status, RunState::Succeeded);
    assert!(seen.is_empty(), "{seen:?}");
    let code = std::fs::read_to_string(app.join("numbers.mjs")).unwrap();
    assert!(code.contains("return 11"), "{code}");
    assert_eq!(
        git_run(&app, &["branch", "--list"]).unwrap().trim(),
        "* main"
    );
}
