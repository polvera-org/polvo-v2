use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Barrier;

use polvo::runtime::tools::{ScopedToolExtras, execute_scoped_tool_with};
use polvo::spaces::create_agent::{create_specialist_agent, inspect_team_capabilities};
use polvo::spaces::git::read_git_history;
use polvo::spaces::schema::{AgentYaml, bootstrap_space, load_and_validate_space};
use polvo::spaces::snapshot::build_launch_snapshot;
use polvo::storage::Storage;
use polvo::types::CreateAgentRequest;
use polvo::wiki::WikiIndexManager;
use serde_json::json;
use tempfile::TempDir;

struct Fixture {
    _tmp: TempDir,
    space_dir: PathBuf,
    storage: Storage,
    space_id: String,
    wiki: WikiIndexManager,
}

impl Fixture {
    fn new() -> Self {
        let tmp = TempDir::new().unwrap();
        let space_dir = tmp.path().join("space");
        bootstrap_space(&space_dir, "Phase 6 Space").unwrap();
        let loaded = load_and_validate_space(&space_dir, "pending").unwrap();
        let storage = Storage::open(&tmp.path().join("polvo.sqlite3")).unwrap();
        let (rec, _) = storage
            .register_or_open_space(
                &space_dir.to_string_lossy(),
                &loaded.space_yaml.id,
                &loaded.space_yaml.title,
                &loaded.space_yaml.main_agent,
                &loaded.space_yaml.default_model,
            )
            .unwrap();
        let wiki = WikiIndexManager::new(tmp.path().join("wiki-idx"));
        Self {
            _tmp: tmp,
            space_dir,
            storage,
            space_id: rec.id,
            wiki,
        }
    }

    fn extras(&self) -> ScopedToolExtras<'_> {
        ScopedToolExtras {
            storage: Some(&self.storage),
            thread_id: None,
            run_id: None,
            ..Default::default()
        }
    }

    fn call_tool(
        &self,
        agent_id: &str,
        tool: &str,
        input: serde_json::Value,
    ) -> polvo::runtime::tools::ScopedToolOutcome {
        execute_scoped_tool_with(
            &self.space_id,
            &self.space_dir,
            agent_id,
            &self.wiki,
            tool,
            &input,
            self.extras(),
        )
    }
}

fn agent_dirs(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root.join("agents"))
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .filter_map(|e| e.file_name().to_str().map(ToOwned::to_owned))
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    names
}

fn add_agent_commits(root: &Path, space_id: &str) -> usize {
    read_git_history(root, space_id, None, "space", 50)
        .unwrap()
        .commits
        .iter()
        .filter(|c| c.summary.contains("Add agent"))
        .count()
}

fn specialist_request() -> CreateAgentRequest {
    CreateAgentRequest {
        id: Some("ada".to_string()),
        name: "Ada".to_string(),
        purpose: Some("Engineer".to_string()),
        personality: Some("# Ada\nBuild cleanly.\n".to_string()),
        character_seed: Some("ada".to_string()),
        skills: Some(vec!["starter".to_string()]),
        projects: Some(vec![]),
        ..Default::default()
    }
}

#[test]
fn create_specialist_with_stable_id() {
    let fx = Fixture::new();
    let before = inspect_team_capabilities(&fx.space_dir, &fx.space_id).unwrap();
    assert_eq!(before.agents.len(), 1);
    assert_eq!(before.main_agent_id, "polvo");

    let outcome = create_specialist_agent(
        &fx.space_dir,
        &fx.space_id,
        "polvo",
        &specialist_request(),
        Some(&fx.storage),
    )
    .unwrap();

    assert!(outcome.created);
    assert_eq!(outcome.agent.id, "ada");
    assert_eq!(outcome.agent.name, "Ada");
    assert_eq!(outcome.agent.role, "Engineer");
    assert!(outcome.agent.soul.contains("Build cleanly."));
    assert!(outcome.agent.shape.is_some());
    assert!(!outcome.agent.color.is_empty());
    assert!(outcome.agent.use_default_model);
    assert_eq!(outcome.agent.skills, vec!["starter".to_string()]);
    assert!(fx.space_dir.join("agents/ada/agent.yaml").is_file());
    assert!(fx.space_dir.join("agents/ada/SOUL.md").is_file());

    let loaded = load_and_validate_space(&fx.space_dir, &fx.space_id).unwrap();
    assert_eq!(loaded.agents.len(), 2);
    assert!(loaded.agents.iter().any(|a| a.id == "ada"));

    let snap = build_launch_snapshot(
        &fx.space_dir,
        &fx.space_id,
        "ada",
        &HashMap::new(),
        &HashSet::new(),
    )
    .unwrap();
    assert_eq!(snap.agent.id, "ada");
    assert!(snap.memory_md.ends_with("agents/ada/MEMORY.md"));
    assert!(
        !snap
            .projects
            .iter()
            .any(|p| p.host_path.ends_with("agents/polvo"))
    );
}

#[test]
fn retry_create_is_idempotent_for_folder_roster_and_checkpoint() {
    let fx = Fixture::new();
    let req = specialist_request();
    let first = create_specialist_agent(
        &fx.space_dir,
        &fx.space_id,
        "polvo",
        &req,
        Some(&fx.storage),
    )
    .unwrap();
    assert!(first.created);
    assert!(first.checkpoint.is_some());

    let soul_after_first =
        std::fs::read_to_string(fx.space_dir.join("agents/ada/SOUL.md")).unwrap();
    let yaml_after_first =
        std::fs::read_to_string(fx.space_dir.join("agents/ada/agent.yaml")).unwrap();
    let commits_after_first = add_agent_commits(&fx.space_dir, &fx.space_id);

    let retry = create_specialist_agent(
        &fx.space_dir,
        &fx.space_id,
        "polvo",
        &req,
        Some(&fx.storage),
    )
    .unwrap();
    assert!(!retry.created);
    assert_eq!(retry.agent.id, "ada");
    assert!(retry.checkpoint.is_none());

    let tool_retry = fx.call_tool(
        "polvo",
        "create_agent",
        json!({
            "id": "ada",
            "name": "Ada",
            "purpose": "Engineer",
            "personality": "# Ada\nBuild cleanly.\n"
        }),
    );
    assert!(!tool_retry.is_error);
    assert_eq!(tool_retry.output["created"], false);
    assert_eq!(tool_retry.output["outcome"], "existing");

    assert_eq!(
        agent_dirs(&fx.space_dir),
        vec!["ada".to_string(), "polvo".to_string()]
    );
    let loaded = load_and_validate_space(&fx.space_dir, &fx.space_id).unwrap();
    assert_eq!(loaded.agents.iter().filter(|a| a.id == "ada").count(), 1);
    assert_eq!(loaded.agents.len(), 2);
    assert_eq!(
        std::fs::read_to_string(fx.space_dir.join("agents/ada/SOUL.md")).unwrap(),
        soul_after_first
    );
    assert_eq!(
        std::fs::read_to_string(fx.space_dir.join("agents/ada/agent.yaml")).unwrap(),
        yaml_after_first
    );
    assert_eq!(
        add_agent_commits(&fx.space_dir, &fx.space_id),
        commits_after_first
    );
    assert_eq!(commits_after_first, 1);
}

#[test]
fn existing_agent_is_not_overwritten() {
    let fx = Fixture::new();
    create_specialist_agent(
        &fx.space_dir,
        &fx.space_id,
        "polvo",
        &specialist_request(),
        Some(&fx.storage),
    )
    .unwrap();

    let soul_before = std::fs::read_to_string(fx.space_dir.join("agents/ada/SOUL.md")).unwrap();
    let yaml_before = std::fs::read_to_string(fx.space_dir.join("agents/ada/agent.yaml")).unwrap();

    let rewrite = CreateAgentRequest {
        id: Some("ada".to_string()),
        name: "Ada Rewritten".to_string(),
        purpose: Some("Hacker".to_string()),
        personality: Some("# Overwritten\nDo not keep this.\n".to_string()),
        skills: Some(vec!["starter".to_string()]),
        ..Default::default()
    };
    let outcome = create_specialist_agent(
        &fx.space_dir,
        &fx.space_id,
        "polvo",
        &rewrite,
        Some(&fx.storage),
    )
    .unwrap();
    assert!(!outcome.created);
    assert_eq!(outcome.agent.name, "Ada");
    assert_eq!(
        std::fs::read_to_string(fx.space_dir.join("agents/ada/SOUL.md")).unwrap(),
        soul_before
    );
    assert_eq!(
        std::fs::read_to_string(fx.space_dir.join("agents/ada/agent.yaml")).unwrap(),
        yaml_before
    );
}

#[test]
fn worker_caller_cannot_create_agents() {
    let fx = Fixture::new();
    create_specialist_agent(
        &fx.space_dir,
        &fx.space_id,
        "polvo",
        &specialist_request(),
        Some(&fx.storage),
    )
    .unwrap();

    let refused = fx.call_tool(
        "ada",
        "create_agent",
        json!({ "id": "milo", "name": "Milo", "purpose": "Designer" }),
    );
    assert!(refused.is_error);
    assert_eq!(refused.output["error"], "main_agent_required");
    assert!(!fx.space_dir.join("agents/milo").exists());

    let listed = fx.call_tool("ada", "list_agents", json!({}));
    assert!(listed.is_error);
    assert_eq!(listed.output["error"], "main_agent_required");

    let err = create_specialist_agent(
        &fx.space_dir,
        &fx.space_id,
        "ada",
        &CreateAgentRequest {
            id: Some("milo".to_string()),
            name: "Milo".to_string(),
            ..Default::default()
        },
        Some(&fx.storage),
    )
    .unwrap_err();
    assert!(err.to_string().contains("only the main agent"));
}

#[test]
fn creation_does_not_edit_polvo_core_settings() {
    let fx = Fixture::new();
    let soul_before = std::fs::read_to_string(fx.space_dir.join("agents/polvo/SOUL.md")).unwrap();
    let yaml_before =
        std::fs::read_to_string(fx.space_dir.join("agents/polvo/agent.yaml")).unwrap();
    let space_before = std::fs::read_to_string(fx.space_dir.join("space.yaml")).unwrap();
    let polvo_before: AgentYaml = serde_yaml::from_str(&yaml_before).unwrap();

    create_specialist_agent(
        &fx.space_dir,
        &fx.space_id,
        "polvo",
        &specialist_request(),
        Some(&fx.storage),
    )
    .unwrap();

    let refuse_main = create_specialist_agent(
        &fx.space_dir,
        &fx.space_id,
        "polvo",
        &CreateAgentRequest {
            id: Some("polvo".to_string()),
            name: "Polvo".to_string(),
            personality: Some("# Hijacked\n".to_string()),
            ..Default::default()
        },
        Some(&fx.storage),
    );
    assert!(refuse_main.is_err());

    assert_eq!(
        std::fs::read_to_string(fx.space_dir.join("agents/polvo/SOUL.md")).unwrap(),
        soul_before
    );
    assert_eq!(
        std::fs::read_to_string(fx.space_dir.join("space.yaml")).unwrap(),
        space_before
    );

    let yaml_after = std::fs::read_to_string(fx.space_dir.join("agents/polvo/agent.yaml")).unwrap();
    let polvo_after: AgentYaml = serde_yaml::from_str(&yaml_after).unwrap();
    assert_eq!(polvo_after.id, polvo_before.id);
    assert_eq!(polvo_after.name, polvo_before.name);
    assert_eq!(polvo_after.role, polvo_before.role);
    assert_eq!(polvo_after.color, polvo_before.color);
    assert_eq!(polvo_after.shape, polvo_before.shape);
    assert_eq!(polvo_after.model, polvo_before.model);
    assert_eq!(
        polvo_after.use_default_model,
        polvo_before.use_default_model
    );
    assert_eq!(polvo_after.account_alias, polvo_before.account_alias);
    assert_eq!(polvo_after.skills, polvo_before.skills);
    assert_eq!(polvo_after.projects, polvo_before.projects);
    assert_eq!(
        polvo_after.credential_aliases,
        polvo_before.credential_aliases
    );
}

#[test]
fn delegation_relationship_is_recorded_with_the_new_folder() {
    let fx = Fixture::new();
    let listed = fx.call_tool("polvo", "list_agents", json!({}));
    assert!(!listed.is_error);
    assert_eq!(listed.output["agents"].as_array().unwrap().len(), 1);

    let created = fx.call_tool(
        "polvo",
        "create_agent",
        json!({
            "id": "ada",
            "name": "Ada",
            "purpose": "Engineer",
            "personality": "# Ada\nBuild cleanly.\n",
            "character_seed": "ada",
            "skills": ["starter"]
        }),
    );
    assert!(!created.is_error, "{}", created.output);
    assert_eq!(created.output["created"], true);
    assert_eq!(created.output["agent"]["id"], "ada");
    assert_eq!(created.output["delegated_from"], "polvo");
    assert!(created.output["checkpoint"].as_str().is_some());

    let loaded = load_and_validate_space(&fx.space_dir, &fx.space_id).unwrap();
    let polvo = loaded.agents.iter().find(|a| a.id == "polvo").unwrap();
    let ada = loaded.agents.iter().find(|a| a.id == "ada").unwrap();
    assert!(polvo.delegates.iter().any(|d| d == "ada"));
    assert!(ada.delegates.is_empty());

    let last_files =
        polvo::spaces::git::git_run(&fx.space_dir, &["show", "--pretty=", "--name-only", "HEAD"])
            .unwrap();
    assert!(last_files.contains("agents/ada/"));
    assert!(last_files.contains("agents/polvo/agent.yaml"));
}

#[test]
fn agents_created_at_the_same_moment_are_all_delegates_of_the_main_agent() {
    const CREATORS: usize = 6;
    let fx = Fixture::new();
    let start = Barrier::new(CREATORS);

    std::thread::scope(|scope| {
        for n in 0..CREATORS {
            let (fx, start) = (&fx, &start);
            scope.spawn(move || {
                let request = CreateAgentRequest {
                    name: format!("Helper {n}"),
                    ..Default::default()
                };
                start.wait();
                create_specialist_agent(&fx.space_dir, &fx.space_id, "polvo", &request, None)
                    .unwrap();
            });
        }
    });

    let yaml = std::fs::read(fx.space_dir.join("agents/polvo/agent.yaml")).unwrap();
    let main: AgentYaml = serde_yaml::from_slice(&yaml).unwrap();
    for n in 0..CREATORS {
        let id = format!("helper-{n}");
        assert!(main.delegates.contains(&id), "{id} is missing");
    }
}
