mod support;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier, mpsc};
use std::time::Duration;

use http::StatusCode;
use polvo::spaces::git::{checkpoint_space, git_run, read_git_history};
use polvo::spaces::lock::lock_agent_files;
use polvo::spaces::schema::bootstrap_space;
use serde_json::json;
use support::Fixture;
use tempfile::TempDir;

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

fn space_with_ada() -> Fixture {
    let fx = Fixture::new(0);
    fx.add_agent("ada", "Ada");
    fx
}

async fn delete(fx: &Fixture, path: &str) {
    let uri = format!("/api/v1/spaces/{}/{path}", fx.space_id);
    let (status, body) = fx.http("DELETE", &uri, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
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
                read_git_history(&repo, &"s1".into(), None, "space", 5).unwrap();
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

#[test]
fn checkpoint_has_nothing_to_commit_when_staged_changes_were_taken_back() {
    let tmp = TempDir::new().unwrap();
    let repo = bootstrapped_space(&tmp);
    let commits = commit_count(&repo);
    let index = repo.join("wiki/index.md");
    let old = std::fs::read(&index).unwrap();
    std::fs::write(&index, "Changed\n").unwrap();
    std::fs::write(repo.join("wiki/new.md"), "New\n").unwrap();
    std::fs::write(repo.join("other.md"), "Other\n").unwrap();
    git_run(&repo, &["add", "--all"]).unwrap();
    std::fs::write(&index, old).unwrap();
    std::fs::remove_file(repo.join("wiki/new.md")).unwrap();
    assert_eq!(
        status(&repo),
        "A  other.md\nMM wiki/index.md\nAD wiki/new.md\n"
    );

    let saved = checkpoint_space(&repo, "ada", "Work", Some(&["wiki"])).unwrap();
    assert_eq!(saved, None);
    assert_eq!(commit_count(&repo), commits);
    assert_eq!(status(&repo), "A  other.md\n");
}

#[tokio::test]
async fn deleting_a_file_leaves_other_uncommitted_files_out() {
    let space = space_with_ada();
    let repo = &space.space_dir;
    std::fs::write(repo.join("wiki/old.md"), "old\n").unwrap();
    checkpoint_space(repo, "user", "Create old", Some(&["wiki/old.md"])).unwrap();
    std::fs::write(repo.join("wiki/unfinished.md"), "draft\n").unwrap();

    delete(&space, "file?root=wiki&path=old.md").await;

    assert_eq!(files_in_commit(repo, "HEAD"), vec!["wiki/old.md"]);
    assert_eq!(status(repo), "?? wiki/unfinished.md\n");
}

#[tokio::test]
async fn deleting_an_agent_leaves_other_uncommitted_files_out() {
    let space = space_with_ada();
    let repo = &space.space_dir;
    std::fs::write(repo.join("wiki/unfinished.md"), "draft\n").unwrap();

    delete(&space, "agents/ada").await;

    let (ada, others): (Vec<_>, Vec<_>) = files_in_commit(repo, "HEAD")
        .into_iter()
        .partition(|f| f.starts_with("agents/ada/"));
    assert!(!ada.is_empty());
    assert_eq!(others, vec!["agents/polvo/agent.yaml"], "ada left its list");
    assert_eq!(status(repo), "?? wiki/unfinished.md\n");
}

#[tokio::test]
async fn other_requests_do_not_wait_for_a_file_save() {
    let fx = Fixture::new(0);
    let (locked, wait_for_lock) = mpsc::channel();
    let (release, wait_for_release) = mpsc::channel();
    let space_dir = fx.space_dir.clone();
    let holder = std::thread::spawn(move || {
        let _guard = lock_agent_files(&space_dir);
        locked.send(()).unwrap();
        wait_for_release.recv_timeout(Duration::from_secs(5))
    });
    wait_for_lock.recv().unwrap();

    let uri = format!("/api/v1/spaces/{}/file", fx.space_id);
    let body = json!({ "root": "wiki", "path": "held.md", "text": "x" });
    let (saved, listed) = tokio::join!(fx.http("POST", &uri, Some(body)), async {
        let listed = fx.http("GET", "/api/v1/spaces", None).await;
        let _ = release.send(());
        listed
    });

    assert_eq!(saved.0, StatusCode::OK);
    assert_eq!(listed.0, StatusCode::OK);
    assert!(
        holder.join().unwrap().is_ok(),
        "the list waited for the save"
    );
}
