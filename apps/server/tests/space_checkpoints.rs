use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier};
use std::time::Duration;

use axum::body::Body;
use http::{Request, StatusCode, header};
use polvo::auth::AuthService;
use polvo::events::EventHub;
use polvo::http::{AppState, build_router};
use polvo::plans::TURN_HOOKS;
use polvo::runtime::ScriptedRuntime;
use polvo::spaces::create_agent::create_specialist_agent;
use polvo::spaces::git::{checkpoint_space, git_run, read_git_history};
use polvo::spaces::schema::{bootstrap_space, load_and_validate_space};
use polvo::storage::Storage;
use polvo::turns::Turns;
use polvo::types::CreateAgentRequest;
use polvo::wiki::WikiIndexManager;
use tempfile::TempDir;
use tower::ServiceExt;

fn bootstrapped_space(tmp: &TempDir) -> PathBuf {
    let space = tmp.path().join("space");
    bootstrap_space(&space, "Checkpoints").unwrap();
    space
}

fn commit_count(repo: &Path) -> usize {
    git_run(repo, &["rev-list", "--count", "HEAD"])
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

fn files_in_commit(repo: &Path, commit: &str) -> Vec<String> {
    git_run(repo, &["show", "--pretty=", "--name-only", commit])
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

fn status(repo: &Path) -> String {
    git_run(repo, &["status", "--porcelain"]).unwrap()
}

struct HttpSpace {
    _tmp: TempDir,
    space_dir: PathBuf,
    space_id: String,
    app: axum::Router,
    bearer: String,
}

impl HttpSpace {
    fn new() -> Self {
        let tmp = TempDir::new().unwrap();
        let space_dir = bootstrapped_space(&tmp);
        let loaded = load_and_validate_space(&space_dir, "pending").unwrap();
        let data_dir = tmp.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let storage = Storage::open(&data_dir.join("polvo.sqlite3")).unwrap();
        let (rec, _) = storage
            .register_or_open_space(
                &space_dir.to_string_lossy(),
                &loaded.space_yaml.id,
                &loaded.space_yaml.title,
                &loaded.space_yaml.main_agent,
                &loaded.space_yaml.default_model,
            )
            .unwrap();
        create_specialist_agent(
            &space_dir,
            &rec.id,
            "polvo",
            &CreateAgentRequest {
                id: Some("ada".to_string()),
                name: "Ada".to_string(),
                purpose: Some("Research".to_string()),
                ..Default::default()
            },
            Some(&storage),
        )
        .unwrap();
        let (auth, _) = AuthService::initialize(&data_dir, 4141, false).unwrap();
        let bearer = auth.install_key().to_string();
        let hub = EventHub::new();
        let turns = Turns::new(
            storage.clone(),
            hub.clone(),
            Arc::new(ScriptedRuntime::new(0)),
            TURN_HOOKS,
        );
        let app = build_router(AppState {
            storage,
            auth,
            hub,
            turns,
            wiki_index: WikiIndexManager::new(data_dir.join("wiki-index")),
            secrets: polvo::broker::SecretStore::open_or_create(&data_dir).unwrap(),
            oauth: polvo::oauth::OAuthHub::new(data_dir.clone()),
            broker: None,
            data_dir_writable: true,
            runtime_mode: "scripted".to_string(),
            web_dist_dir: tmp.path().join("dist"),
        });
        Self {
            _tmp: tmp,
            space_dir,
            space_id: rec.id,
            app,
            bearer,
        }
    }

    async fn delete(&self, path: &str) {
        let request = Request::builder()
            .method("DELETE")
            .uri(format!("/api/v1/spaces/{}/{path}", self.space_id))
            .header(header::HOST, "127.0.0.1:4141")
            .header(header::AUTHORIZATION, format!("Bearer {}", self.bearer))
            .body(Body::empty())
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
}

#[test]
fn parallel_checkpoints_commit_only_their_own_paths() {
    const WRITERS: usize = 8;
    let tmp = TempDir::new().unwrap();
    let repo = bootstrapped_space(&tmp);
    let commits_before = commit_count(&repo);

    let start = Arc::new(Barrier::new(WRITERS));
    let reading = Arc::new(AtomicBool::new(true));
    let reader = {
        let (repo, reading) = (repo.clone(), reading.clone());
        std::thread::spawn(move || {
            while reading.load(Ordering::Relaxed) {
                read_git_history(&repo, "s1", None, "space", 5).unwrap();
            }
        })
    };
    let writers: Vec<_> = (0..WRITERS)
        .map(|n| {
            let (repo, start) = (repo.clone(), start.clone());
            std::thread::spawn(move || {
                let rel = format!("wiki/note-{n}.md");
                std::fs::write(repo.join(&rel), format!("note {n}\n")).unwrap();
                start.wait();
                let sha = checkpoint_space(&repo, "ada", "Save note", Some(&[&rel]))
                    .unwrap()
                    .expect("a new file makes a commit");
                (sha, rel)
            })
        })
        .collect();
    let saved: Vec<_> = writers.into_iter().map(|w| w.join().unwrap()).collect();
    reading.store(false, Ordering::Relaxed);
    reader.join().unwrap();

    for (sha, rel) in saved {
        assert_eq!(files_in_commit(&repo, &sha), vec![rel]);
    }
    assert_eq!(commit_count(&repo), commits_before + WRITERS);
    assert_eq!(status(&repo), "");
}

#[test]
fn checkpoint_waits_for_a_short_index_lock() {
    let tmp = TempDir::new().unwrap();
    let repo = bootstrapped_space(&tmp);
    let lock = repo.join(".git/index.lock");
    std::fs::write(&lock, "").unwrap();
    std::fs::write(repo.join("wiki/index.md"), "changed\n").unwrap();
    let release = {
        let lock = lock.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            std::fs::remove_file(lock).unwrap();
        })
    };

    let saved = checkpoint_space(&repo, "user", "Edit index", Some(&["wiki/index.md"]));
    release.join().unwrap();

    assert!(saved.unwrap().is_some());
    assert_eq!(status(&repo), "");
}

#[test]
fn checkpoint_reports_a_lasting_index_lock_and_keeps_it() {
    let tmp = TempDir::new().unwrap();
    let repo = bootstrapped_space(&tmp);
    let lock = repo.join(".git/index.lock");
    std::fs::write(&lock, "").unwrap();
    std::fs::write(repo.join("wiki/index.md"), "changed\n").unwrap();

    let err = checkpoint_space(&repo, "user", "Edit index", Some(&["wiki/index.md"])).unwrap_err();

    assert!(err.to_string().contains("index.lock"), "{err}");
    assert!(lock.exists());
}

#[test]
fn checkpoint_treats_brackets_in_file_names_literally() {
    let tmp = TempDir::new().unwrap();
    let repo = bootstrapped_space(&tmp);
    std::fs::write(repo.join("wiki/[a].md"), "wanted\n").unwrap();
    std::fs::write(repo.join("wiki/a.md"), "not wanted\n").unwrap();

    checkpoint_space(&repo, "user", "Create note", Some(&["wiki/[a].md"])).unwrap();

    assert_eq!(files_in_commit(&repo, "HEAD"), vec!["wiki/[a].md"]);
    assert_eq!(status(&repo), "?? wiki/a.md\n");
}

#[test]
fn checkpoint_saves_the_changed_paths_when_another_path_was_never_tracked() {
    let tmp = TempDir::new().unwrap();
    let repo = bootstrapped_space(&tmp);
    std::fs::write(repo.join("wiki/new-name.md"), "renamed\n").unwrap();

    let saved = checkpoint_space(
        &repo,
        "user",
        "Rename wiki note",
        Some(&["wiki/never-committed.md", "wiki/new-name.md"]),
    );

    assert!(saved.unwrap().is_some());
    assert_eq!(files_in_commit(&repo, "HEAD"), vec!["wiki/new-name.md"]);
}

#[test]
fn checkpoint_of_no_paths_commits_nothing() {
    let tmp = TempDir::new().unwrap();
    let repo = bootstrapped_space(&tmp);
    std::fs::write(repo.join("wiki/unfinished.md"), "draft\n").unwrap();

    assert!(
        checkpoint_space(&repo, "user", "Nothing", Some(&[]))
            .unwrap()
            .is_none()
    );
    assert_eq!(status(&repo), "?? wiki/unfinished.md\n");
}

#[tokio::test]
async fn deleting_a_file_leaves_other_uncommitted_files_out() {
    let space = HttpSpace::new();
    let repo = &space.space_dir;
    std::fs::write(repo.join("wiki/old.md"), "old\n").unwrap();
    checkpoint_space(repo, "user", "Create old", Some(&["wiki/old.md"])).unwrap();
    std::fs::write(repo.join("wiki/unfinished.md"), "draft\n").unwrap();

    space.delete("file?root=wiki&path=old.md").await;

    assert_eq!(files_in_commit(repo, "HEAD"), vec!["wiki/old.md"]);
    assert_eq!(status(repo), "?? wiki/unfinished.md\n");
}

#[tokio::test]
async fn deleting_an_agent_leaves_other_uncommitted_files_out() {
    let space = HttpSpace::new();
    let repo = &space.space_dir;
    std::fs::write(repo.join("wiki/unfinished.md"), "draft\n").unwrap();

    space.delete("agents/ada").await;

    let committed = files_in_commit(repo, "HEAD");
    assert!(!committed.is_empty());
    assert!(
        committed.iter().all(|f| f.starts_with("agents/ada/")),
        "{committed:?}"
    );
    assert_eq!(status(repo), "?? wiki/unfinished.md\n");
}
