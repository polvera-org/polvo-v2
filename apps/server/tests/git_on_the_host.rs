//! Agents can write a project's `.git/config` and the files of the wiki. Nothing they put there may
//! start a program when Polvo runs Git on the host.

mod support;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use http::StatusCode;
use polvo::runtime::{RoutedRuntime, Runtime, RuntimeEvent, TurnRequest};
use polvo::spaces::git::{
    checkpoint_space, git_run, initialize_ordinary_folder_history, read_git_history,
};
use polvo::spaces::schema::bootstrap_space;
use polvo::types::GitHistoryResponse;
use polvo::wiki::commit_wiki_changes;
use serde_json::json;
use support::Fixture;
use tempfile::TempDir;

/// A script that leaves a mark when it runs.
struct Program {
    path: PathBuf,
    mark: PathBuf,
}

impl Program {
    fn new(dir: &Path) -> Self {
        let (path, mark) = (dir.join("program.sh"), dir.join("program-ran"));
        std::fs::write(
            &path,
            format!("#!/bin/sh\necho \"$0 $*\" >> '{}'\n", mark.display()),
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self { path, mark }
    }

    fn assert_never_ran(&self) {
        let runs = std::fs::read_to_string(&self.mark).unwrap_or_default();
        assert_eq!(runs, "", "an agent's program ran on the host");
    }

    /// Proves that the repository would run the program: plain `git status` in it does.
    fn assert_runs_in(&self, repo: &Path) {
        let _ = plain_git(repo, &["status"]);
        std::fs::remove_file(&self.mark).expect("git status runs the program");
    }

    fn set(&self, repo: &Path, key: &str) {
        git_run(repo, &["config", key, &self.path.to_string_lossy()]).unwrap();
    }
}

/// Git without the settings of `git_run`.
fn plain_git(repo: &Path, args: &[&str]) -> std::process::Output {
    std::process::Command::new("git")
        .current_dir(repo)
        .args(args)
        .output()
        .unwrap()
}

fn commit_all(repo: &Path, message: &str) {
    git_run(repo, &["add", "-A"]).unwrap();
    let who = ["-c", "user.name=a", "-c", "user.email=a@a"];
    git_run(repo, &[&who[..], &["commit", "-m", message]].concat()).unwrap();
}

fn repository(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    git_run(dir, &["init", "-b", "main"]).unwrap();
    std::fs::write(dir.join("a.txt"), "one\n").unwrap();
    commit_all(dir, "First");
    std::fs::write(dir.join("a.txt"), "two\n").unwrap();
    commit_all(dir, "Second");
}

/// Makes `git status` in `repo` run the program in two ways.
fn booby_trap(repo: &Path, program: &Program) {
    std::fs::write(repo.join(".gitattributes"), "* filter=agent\n").unwrap();
    std::fs::write(repo.join("a.txt"), "six\n").unwrap();
    for key in ["core.fsmonitor", "filter.agent.clean"] {
        git_run(repo, &["config", "--unset-all", "core.fsmonitor"]).ok();
        program.set(repo, key);
        program.assert_runs_in(repo);
    }
    program.set(repo, "core.fsmonitor");
}

async fn attach_as(fx: &Fixture, dir: &Path, alias: &str) -> (StatusCode, serde_json::Value) {
    let uri = format!("/api/v1/spaces/{}/projects", fx.space_id);
    let body = json!({ "local_path": dir, "alias": alias });
    fx.http("POST", &uri, Some(body)).await
}

async fn attach(fx: &Fixture, dir: &Path) -> (StatusCode, serde_json::Value) {
    attach_as(fx, dir, "app").await
}

async fn project_history(fx: &Fixture) -> GitHistoryResponse {
    let uri = format!("/api/v1/spaces/{}/projects/app/history", fx.space_id);
    let (status, body) = fx.http("GET", &uri, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    serde_json::from_value(body).unwrap()
}

#[tokio::test]
async fn a_project_with_fsmonitor_and_a_clean_filter_runs_no_program() {
    let fx = Fixture::new(0);
    let program = Program::new(fx.tmp.path());
    let project = fx.tmp.path().join("app");
    repository(&project);
    booby_trap(&project, &program);

    let (status, body) = attach(&fx, &project).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["projects"][0]["branch"], "main");
    assert_eq!(project_history(&fx).await.commits.len(), 2);

    program.assert_never_ran();
}

#[tokio::test]
async fn a_signed_commit_in_a_project_does_not_run_its_gpg_program() {
    let fx = Fixture::new(0);
    let program = Program::new(fx.tmp.path());
    let project = fx.tmp.path().join("app");
    repository(&project);
    let commit = git_run(&project, &["cat-file", "commit", "HEAD"]).unwrap();
    let signed = commit.replacen(
        "\n\n",
        "\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n x\n -----END PGP SIGNATURE-----\n\n",
        1,
    );
    let file = fx.tmp.path().join("commit");
    std::fs::write(&file, signed).unwrap();
    let hash = ["hash-object", "-t", "commit", "-w", &file.to_string_lossy()];
    let sha = git_run(&project, &hash).unwrap();
    git_run(&project, &["update-ref", "HEAD", sha.trim()]).unwrap();
    git_run(&project, &["config", "log.showSignature", "true"]).unwrap();
    program.set(&project, "gpg.program");
    plain_git(&project, &["log"]);
    std::fs::remove_file(&program.mark).expect("git log runs the program");

    attach(&fx, &project).await;
    assert_eq!(project_history(&fx).await.commits[0].summary, "Second");

    program.assert_never_ran();
}

#[tokio::test]
async fn a_project_without_its_last_commit_does_not_fetch_it() {
    let fx = Fixture::new(0);
    let program = Program::new(fx.tmp.path());
    let project = fx.tmp.path().join("app");
    repository(&project);
    let last = git_run(&project, &["rev-parse", "HEAD"]).unwrap();
    let (dir, name) = last.trim().split_at(2);
    std::fs::remove_file(project.join(".git/objects").join(dir).join(name)).unwrap();
    for (key, value) in [
        ("core.repositoryFormatVersion", "1"),
        ("extensions.partialClone", "origin"),
        ("remote.origin.promisor", "true"),
        ("remote.origin.url", "."),
    ] {
        git_run(&project, &["config", key, value]).unwrap();
    }
    program.set(&project, "remote.origin.uploadpack");
    assert!(!plain_git(&project, &["log"]).status.success());
    std::fs::remove_file(&program.mark).expect("git log fetches, which runs the program");

    attach(&fx, &project).await;
    project_history(&fx).await;

    program.assert_never_ran();
}

#[test]
fn a_repository_in_the_wiki_runs_no_program_and_the_other_notes_are_saved() {
    let fx = Fixture::new(0);
    let program = Program::new(fx.tmp.path());
    let (space, wiki) = (&fx.space_dir, fx.space_dir.join("wiki"));
    let save = || {
        commit_wiki_changes(
            &fx.services.wiki_index,
            &fx.space_id,
            space,
            &"polvo".into(),
        )
        .unwrap();
        read_git_history(space, &fx.space_id, None, "space", 5).unwrap();
    };
    let is_saved = |path: &str| !git_run(space, &["ls-files", path]).unwrap().is_empty();

    let nested = wiki.join("clone");
    repository(&nested);
    booby_trap(&nested, &program);
    std::fs::write(wiki.join("one.md"), "one\n").unwrap();
    save();
    program.assert_never_ran();
    assert!(is_saved("wiki/one.md"));
    assert!(!is_saved("wiki/clone"));

    // A space may already track the repository, for example from an older version.
    commit_all(space, "Track the clone");
    assert!(is_saved("wiki/clone"));
    std::fs::write(nested.join("a.txt"), "ten\n").unwrap();
    std::fs::write(wiki.join("one.md"), "changed\n").unwrap();
    std::fs::write(wiki.join("two.md"), "two\n").unwrap();
    save();
    program.assert_never_ran();
    assert!(is_saved("wiki/two.md"));
    assert_eq!(git_run(space, &["diff", "--", "wiki/one.md"]).unwrap(), "");

    // The agent can also make a repository of the wiki itself.
    git_run(&wiki, &["init", "-b", "main"]).unwrap();
    program.set(&wiki, "core.fsmonitor");
    program.set(&wiki, "filter.agent.clean");
    std::fs::write(wiki.join(".gitattributes"), "* filter=agent\n").unwrap();
    std::fs::write(wiki.join("three.md"), "three\n").unwrap();
    save();
    program.assert_never_ran();
    assert!(is_saved("wiki/three.md"));
}

#[test]
fn a_folder_that_holds_a_repository_gets_its_history_without_running_a_program() {
    let tmp = TempDir::new().unwrap();
    let program = Program::new(tmp.path());
    let folder = tmp.path().join("folder");
    repository(&folder.join("nested"));
    booby_trap(&folder.join("nested"), &program);
    std::fs::write(folder.join("note.md"), "note\n").unwrap();

    assert!(
        initialize_ordinary_folder_history(&folder)
            .unwrap()
            .is_some()
    );

    program.assert_never_ran();
    let saved = git_run(&folder, &["ls-files"]).unwrap();
    assert_eq!(saved, ".gitignore\nnote.md\n");
}

/// An agent can make the settings of a space unreadable. The turn would not know its network.
#[tokio::test]
async fn a_turn_in_a_space_it_cannot_read_fails_and_says_why() {
    let fx = Fixture::new(0);
    std::fs::write(fx.space_dir.join("space.yaml"), "id: [").unwrap();
    let runtime = RoutedRuntime::new(fx.live_runtime());
    for harness in ["crab", "claude"] {
        let turn = TurnRequest {
            space_id: fx.space_id.clone(),
            agent_id: "polvo".into(),
            run_id: harness.into(),
            project_dir: fx.space_dir.to_string_lossy().to_string(),
            harness_override: Some(harness.to_string()),
            ..Default::default()
        };
        let (sink, mut events) = tokio::sync::mpsc::channel(8);
        runtime.run_turn(turn, sink).await;

        let mut end = None;
        while let Some(event) = events.recv().await {
            if let RuntimeEvent::RunFinished { error, .. } = event {
                end = error;
            }
        }
        let error = end.unwrap();
        assert_eq!(error.code, "invalid_space", "{harness}");
        assert!(error.message.contains("space.yaml"), "{}", error.message);
    }
}

/// With such a project, agents could write the `.git/config` of the space itself.
#[tokio::test]
async fn a_folder_that_holds_a_space_cannot_be_a_project() {
    let fx = Fixture::new(0);
    git_run(fx.tmp.path(), &["init"]).unwrap();

    for dir in [fx.tmp.path(), &fx.space_dir] {
        let (status, body) = attach(&fx, dir).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
}

/// The data directory holds the secrets of every space.
#[tokio::test]
async fn a_folder_that_a_sandbox_cannot_have_is_not_attached_and_does_not_stop_a_turn() {
    let fx = Fixture::new(0);
    let data_dir = fx.services.data_dir.canonicalize().unwrap();
    let parent = data_dir.parent().unwrap();
    let refused = [
        parent,
        &data_dir,
        &data_dir.join("homes"),
        Path::new("/usr"),
    ];
    for dir in refused {
        let (status, body) = attach(&fx, dir).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        let message = body["error"]["message"].as_str().unwrap();
        assert!(message.contains("Agents cannot work in"), "{message}");
    }
    assert!(!data_dir.join("homes/.git").exists());

    // Earlier versions accepted it. Not `parent`: it holds the space, which Polvo then refuses.
    let app = fx.tmp.path().join("app");
    repository(&app);
    attach(&fx, &app).await;
    let old = data_dir.to_string_lossy();
    fx.storage
        .upsert_project_binding(&fx.space_id, "old", "old", &old, "git_repo")
        .unwrap();
    let uri = format!("/api/v1/spaces/{}/agents/polvo", fx.space_id);
    let both = json!({ "projects": ["old", "app"] });
    let (status, body) = fx.http("PATCH", &uri, Some(both)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let turn = TurnRequest {
        space_id: fx.space_id.clone(),
        agent_id: "polvo".into(),
        ..Default::default()
    };
    let prepared = fx.live_runtime().prepare_turn(&turn).await.unwrap();
    let prompt = &prepared.system_prompt;
    assert!(
        prompt.contains("Project 'old': Agents cannot work in"),
        "{prompt}"
    );
    let app = app.canonicalize().unwrap();
    assert!(prepared.env.mounts.iter().any(|m| m.host_path == app));
    assert!(prepared.env.mounts.iter().all(|m| m.host_path != data_dir));
}

/// Agents can write the `.git/config` of a space in a project.
#[tokio::test]
async fn a_space_cannot_be_in_a_project() {
    let fx = Fixture::new(0);
    let project = fx.tmp.path().join("app");
    repository(&project);
    attach(&fx, &project).await;
    let old = project.join("old");
    bootstrap_space(&old, "Old").unwrap();
    let link = fx.tmp.path().join("link");
    std::os::unix::fs::symlink(&project, &link).unwrap();

    for dir in [project.join("new"), old, link.join("new")] {
        let body = json!({ "root_path": dir });
        let (status, body) = fx.http("POST", "/api/v1/spaces", Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
    assert!(!project.join("new/space.yaml").exists());
}

async fn assign(fx: &Fixture, projects: &[&str]) {
    let uri = format!("/api/v1/spaces/{}/agents/polvo", fx.space_id);
    let body = json!({ "projects": projects });
    let (status, body) = fx.http("PATCH", &uri, Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

fn main_agent_turn(fx: &Fixture) -> TurnRequest {
    TurnRequest {
        space_id: fx.space_id.clone(),
        agent_id: "polvo".into(),
        ..Default::default()
    }
}

#[tokio::test]
async fn a_link_left_in_place_of_a_project_is_not_followed() {
    let fx = Fixture::new(0);
    let (project, secret) = (fx.tmp.path().join("app"), fx.tmp.path().join("secret"));
    for dir in [&project, &secret] {
        repository(dir);
    }
    attach(&fx, &project).await;
    assign(&fx, &["app"]).await;
    let crab = fx.live_runtime();
    let before = crab.prepare_turn(&main_agent_turn(&fx)).await.unwrap();
    let files = format!(
        "/api/v1/spaces/{}/file?root=projects&path=app/a.txt",
        fx.space_id
    );
    let (_, read) = fx.http("GET", &files, None).await;
    assert_eq!(read["text"], "two\n", "{read}");
    let real = project.canonicalize().unwrap();
    assert!(before.env.mounts.iter().any(|m| m.host_path == real));

    std::fs::rename(&project, fx.tmp.path().join("moved")).unwrap();
    std::os::unix::fs::symlink(&secret, &project).unwrap();

    // A turn that was prepared before the swap.
    let error = crab.sandbox_spawner(&before.env).await.err().unwrap();
    assert!(error.to_string().contains("a link replaced"), "{error:#}");
    // Later turns.
    let after = crab.prepare_turn(&main_agent_turn(&fx)).await.unwrap();
    let secret = secret.canonicalize().unwrap();
    assert!(after.env.mounts.iter().all(|m| m.host_path != secret));
    assert!(after.env.mounts.iter().all(|m| m.guest_path != real));
    assert_ne!(Path::new(&after.env.default_cwd), real);
    let missing = "Project 'app' has no folder on this machine, or a link replaced";
    assert!(after.system_prompt.contains(missing));
    let (status, read) = fx.http("GET", &files, None).await;
    assert_ne!(status, StatusCode::OK, "{read}");
}

/// Older versions attached a project inside another. An agent of the outer one could swap the
/// folder of the inner one for a link while the sandbox starts.
#[tokio::test]
async fn nested_projects_from_an_older_version_are_not_mounted() {
    let fx = Fixture::new(0);
    let (app, other) = (fx.tmp.path().join("app"), fx.tmp.path().join("other"));
    let inner = app.join("inner");
    for dir in [&app, &inner, &other] {
        repository(dir);
    }
    attach(&fx, &app).await;
    attach_as(&fx, &other, "other").await;
    let inner = inner.canonicalize().unwrap();
    fx.storage
        .upsert_project_binding(
            &fx.space_id,
            "inner",
            "inner",
            &inner.to_string_lossy(),
            "git_repo",
        )
        .unwrap();
    assign(&fx, &["app", "inner", "other"]).await;

    let prepared = fx
        .live_runtime()
        .prepare_turn(&main_agent_turn(&fx))
        .await
        .unwrap();

    let prompt = &prepared.system_prompt;
    for alias in ["app", "inner"] {
        let missing = format!("Project '{alias}': it is inside the project");
        assert!(prompt.contains(&missing), "{prompt}");
    }
    let mounted = |dir: &Path| {
        let dir = dir.canonicalize().unwrap();
        prepared.env.mounts.iter().any(|m| m.host_path == dir)
    };
    assert!(!mounted(&app) && !mounted(&inner) && mounted(&other));
}

/// A space from before the check above can sit in a project, so agents can write its Git config.
/// Polvo commits there, which reads the working files.
#[test]
fn a_space_whose_git_config_names_programs_runs_none_of_them() {
    let fx = Fixture::new(0);
    let program = Program::new(fx.tmp.path());
    let space = &fx.space_dir;
    let hooks = fx.tmp.path().join("hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    for hook in ["pre-commit", "post-commit", "reference-transaction"] {
        std::os::unix::fs::symlink(&program.path, hooks.join(hook)).unwrap();
    }
    git_run(
        space,
        &["config", "core.hooksPath", &hooks.to_string_lossy()],
    )
    .unwrap();
    git_run(space, &["config", "commit.gpgSign", "true"]).unwrap();
    for key in ["core.fsmonitor", "gpg.program", "filter.agent.clean"] {
        program.set(space, key);
    }
    // `=` in the name of a driver must not split it from its value.
    let odd = "filter.a=b.clean";
    git_run(space, &["config", odd, &program.path.to_string_lossy()]).unwrap();
    std::fs::write(
        space.join(".gitattributes"),
        "*.md filter=agent\n*.txt filter=a=b\n",
    )
    .unwrap();
    std::fs::write(space.join("note.md"), "note\n").unwrap();
    std::fs::write(space.join("note.txt"), "note\n").unwrap();

    let saved = checkpoint_space(space, "user", "Save", None).unwrap();
    read_git_history(space, &fx.space_id, None, "space", 5).unwrap();

    program.assert_never_ran();
    assert!(saved.is_some());
    assert!(!git_run(space, &["ls-files", "note.md"]).unwrap().is_empty());
}

/// Agents can write everything in a project. Inside another project, its folder could be swapped
/// for a link, and Polvo would start Git where agents write. Around a space, they could change it.
#[tokio::test]
async fn a_project_is_never_inside_another_project_or_a_space_and_never_holds_one() {
    let fx = Fixture::new(0);
    let outer = fx.tmp.path().join("outer");
    let app = outer.join("app");
    repository(&app);
    repository(&app.join("repo"));
    let (status, body) = attach(&fx, &app).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = attach_as(&fx, &app, "again").await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let space = &fx.space_dir;
    let refused = [
        app.join("repo"),
        app.join("docs"),
        outer.clone(),
        space.join("wiki"),
        space.join(".git"),
    ];
    for dir in refused {
        let (status, body) = attach_as(&fx, &dir, "nested").await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{}: {body}", dir.display());
        assert_eq!(body["error"]["code"], "project_attach_failed", "{body}");
    }
    // An agent of `app` removes its Git. Polvo would then start one in a folder inside it.
    std::fs::remove_dir_all(app.join(".git")).unwrap();
    let (status, body) = attach_as(&fx, &app.join("inner"), "inner").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    for dir in [app.join("inner"), outer, space.join(".git")] {
        assert!(!dir.join(".git").exists(), "{}", dir.display());
    }
}

/// The name of a driver can be bytes that are not UTF-8.
#[test]
fn a_filter_whose_name_is_not_utf8_does_not_run() {
    let fx = Fixture::new(0);
    let program = Program::new(fx.tmp.path());
    let space = &fx.space_dir;
    let mut config = std::fs::read(space.join(".git/config")).unwrap();
    config.extend(b"[filter \"\xff\"]\n\tclean = ");
    config.extend(program.path.as_os_str().as_encoded_bytes());
    config.extend(b"\n");
    std::fs::write(space.join(".git/config"), config).unwrap();
    std::fs::write(space.join(".gitattributes"), b"* filter=\xff\n").unwrap();
    std::fs::write(space.join("note.md"), "note\n").unwrap();
    program.assert_runs_in(space);

    let saved = checkpoint_space(space, "user", "Save", None).unwrap();

    program.assert_never_ran();
    assert!(saved.is_some());
}

/// Older versions let a space be made inside a project. Polvo neither opens it nor runs its agents.
#[tokio::test]
async fn a_space_that_an_older_version_made_in_a_project_is_refused() {
    let fx = Fixture::new(0);
    let project = fx.tmp.path().join("app");
    repository(&project);
    let old = project.join("old");
    bootstrap_space(&old, "Old").unwrap();
    let old = old.canonicalize().unwrap();
    let (rec, _) = fx
        .storage
        .register_or_open_space(&old.to_string_lossy(), "old", "Old", &"polvo".into(), "m")
        .unwrap();
    let uri = format!("/api/v1/spaces/{}", rec.id);
    let (status, _) = fx.http("GET", &uri, None).await;
    assert_eq!(status, StatusCode::OK);

    // Polvo now refuses to attach it, as `a_folder_that_holds_a_space_cannot_be_a_project` shows.
    let path = project.canonicalize().unwrap();
    fx.storage
        .upsert_project_binding(
            &fx.space_id,
            "app",
            "app",
            &path.to_string_lossy(),
            "git_repo",
        )
        .unwrap();

    let (status, body) = fx.http("GET", &uri, None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"]["code"], "space_in_a_project", "{body}");
    let (status, _) = fx.http("GET", &format!("{uri}/history"), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let turn = TurnRequest {
        space_id: rec.id.clone(),
        agent_id: "polvo".into(),
        ..Default::default()
    };
    let error = fx.live_runtime().prepare_turn(&turn).await.err().unwrap();
    assert_eq!(error.code, "invalid_space");
    assert!(
        error.message.contains("inside the project"),
        "{}",
        error.message
    );

    // Older versions also let a project be made inside a space.
    let uri = format!("/api/v1/spaces/{}", fx.space_id);
    let (status, _) = fx.http("GET", &uri, None).await;
    assert_eq!(status, StatusCode::OK);
    let wiki = fx.space_dir.join("wiki").canonicalize().unwrap();
    let wiki = wiki.to_string_lossy();
    fx.storage
        .upsert_project_binding(&fx.space_id, "wiki", "wiki", &wiki, "subfolder")
        .unwrap();
    let (status, body) = fx.http("GET", &uri, None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"]["code"], "space_in_a_project", "{body}");
}
