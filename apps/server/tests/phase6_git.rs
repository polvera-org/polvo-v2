use std::path::{Path, PathBuf};
use std::process::Command;

use std::sync::Arc;

use polvo::events::EventHub;
use polvo::git::{
    AcquireOutcome, WriterRequest, acquire_writers, canonical_project_path, finish_owner,
    isolated_checkout_count, list_checkouts, reconcile_interrupted_git, resume_deferred_turns,
};
use polvo::runtime::ScriptedRuntime;
use polvo::storage::Storage;
use polvo::storage::git_traits::GitDeferredRecord;
use tempfile::TempDir;

struct RepoFx {
    _tmp: TempDir,
    repo: PathBuf,
    storage: Storage,
}

impl RepoFx {
    fn new() -> Self {
        let tmp = TempDir::new().unwrap();
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-b", "main"]);
        std::fs::write(repo.join("README.md"), "base\n").unwrap();
        git(&repo, &["add", "-A"]);
        git_commit(&repo, "base");
        let storage = Storage::open(&tmp.path().join("polvo.sqlite3")).unwrap();
        Self {
            _tmp: tmp,
            repo,
            storage,
        }
    }

    fn canon(&self) -> String {
        canonical_project_path(&self.repo)
            .unwrap()
            .to_string_lossy()
            .to_string()
    }
}

fn git(repo: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(repo)
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
}

fn git_commit(repo: &Path, message: &str) {
    git(
        repo,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@local",
            "commit",
            "-m",
            message,
        ],
    );
}

fn req(owner: &str, repo: &Path) -> WriterRequest {
    WriterRequest {
        space_id: None,
        owner_kind: "test".to_string(),
        owner_id: owner.to_string(),
        run_id: Some(owner.to_string()),
        paths: vec![repo.to_path_buf()],
    }
}

fn grant_path(outcome: AcquireOutcome) -> PathBuf {
    match outcome {
        AcquireOutcome::Granted { grants } => grants[0].checkout_path.clone(),
        AcquireOutcome::Deferred { reason } => panic!("expected grant, deferred: {reason}"),
    }
}

fn write_and_commit(checkout: &Path, file: &str, body: &str, message: &str) {
    std::fs::write(checkout.join(file), body).unwrap();
    git(checkout, &["add", file]);
    git_commit(checkout, message);
}

#[test]
fn sequential_direct_tasks_create_zero_isolated_checkouts() {
    let fx = RepoFx::new();
    for owner in ["task-1", "task-2", "task-3"] {
        let checkout = grant_path(acquire_writers(&fx.storage, &req(owner, &fx.repo)).unwrap());
        assert_eq!(
            std::fs::canonicalize(&checkout).unwrap(),
            std::fs::canonicalize(&fx.repo).unwrap()
        );
        write_and_commit(&checkout, &format!("{owner}.txt"), owner, owner);
        finish_owner(&fx.storage, owner, true).unwrap();
    }
    assert_eq!(
        isolated_checkout_count(&fx.storage, &fx.canon()).unwrap(),
        0
    );
    assert!(fx.repo.join("task-1.txt").exists());
    assert!(fx.repo.join("task-3.txt").exists());
}

#[test]
fn concurrent_writers_survive_intervening_target_commit() {
    let fx = RepoFx::new();
    std::fs::write(
        fx.repo.join("verify.sh"),
        "#!/bin/sh\ntest -f writer-a.txt && test -f writer-b.txt && test -f intervening.txt\n",
    )
    .unwrap();
    git(&fx.repo, &["add", "verify.sh"]);
    git_commit(&fx.repo, "add verify");

    let live = grant_path(acquire_writers(&fx.storage, &req("writer-a", &fx.repo)).unwrap());
    let isolated = grant_path(acquire_writers(&fx.storage, &req("writer-b", &fx.repo)).unwrap());
    assert_ne!(
        std::fs::canonicalize(&live).unwrap(),
        std::fs::canonicalize(&isolated).unwrap()
    );
    assert!(isolated.join(".git").is_dir());
    assert_eq!(
        isolated_checkout_count(&fx.storage, &fx.canon()).unwrap(),
        1
    );

    write_and_commit(&live, "writer-a.txt", "from-a\n", "writer a");
    write_and_commit(&live, "intervening.txt", "target advanced\n", "intervening");
    write_and_commit(&isolated, "writer-b.txt", "from-b\n", "writer b");

    finish_owner(&fx.storage, "writer-a", true).unwrap();
    let finished = finish_owner(&fx.storage, "writer-b", true).unwrap();
    assert!(finished.conflict == false);
    assert_eq!(finished.verification.as_deref(), Some("passed"));
    assert!(fx.repo.join("writer-a.txt").exists());
    assert!(fx.repo.join("writer-b.txt").exists());
    assert!(fx.repo.join("intervening.txt").exists());
    assert!(!isolated.exists());
    let records = list_checkouts(&fx.storage, &fx.canon()).unwrap();
    assert_eq!(records[0].state, "cleaned");
    assert!(records[0].result_commit.is_some());
}

#[test]
fn dirty_user_checkout_serializes_and_preserves_dirty_files() {
    let fx = RepoFx::new();
    std::fs::write(fx.repo.join("user-wip.txt"), "do not stash\n").unwrap();
    let live = grant_path(acquire_writers(&fx.storage, &req("writer-a", &fx.repo)).unwrap());
    assert_eq!(
        std::fs::canonicalize(&live).unwrap(),
        std::fs::canonicalize(&fx.repo).unwrap()
    );
    match acquire_writers(&fx.storage, &req("writer-b", &fx.repo)).unwrap() {
        AcquireOutcome::Deferred { reason } => {
            assert!(reason.contains("uncommitted"), "{reason}");
        }
        AcquireOutcome::Granted { .. } => panic!("dirty checkout must serialize"),
    }
    assert_eq!(
        std::fs::read_to_string(fx.repo.join("user-wip.txt")).unwrap(),
        "do not stash\n"
    );
    assert_eq!(
        isolated_checkout_count(&fx.storage, &fx.canon()).unwrap(),
        0
    );
    finish_owner(&fx.storage, "writer-a", true).unwrap();
    let second = grant_path(acquire_writers(&fx.storage, &req("writer-b", &fx.repo)).unwrap());
    assert_eq!(
        std::fs::canonicalize(&second).unwrap(),
        std::fs::canonicalize(&fx.repo).unwrap()
    );
    assert_eq!(
        std::fs::read_to_string(fx.repo.join("user-wip.txt")).unwrap(),
        "do not stash\n"
    );
}

#[test]
fn conflicting_edits_preserve_both_sides() {
    let fx = RepoFx::new();
    std::fs::write(fx.repo.join("shared.txt"), "base\n").unwrap();
    git(&fx.repo, &["add", "shared.txt"]);
    git_commit(&fx.repo, "shared");

    let live = grant_path(acquire_writers(&fx.storage, &req("writer-a", &fx.repo)).unwrap());
    let isolated = grant_path(acquire_writers(&fx.storage, &req("writer-b", &fx.repo)).unwrap());
    write_and_commit(&live, "shared.txt", "from-a\n", "a edit");
    write_and_commit(&isolated, "shared.txt", "from-b\n", "b edit");

    finish_owner(&fx.storage, "writer-a", true).unwrap();
    let finished = finish_owner(&fx.storage, "writer-b", true).unwrap();
    assert!(finished.conflict);
    assert_eq!(
        std::fs::read_to_string(fx.repo.join("shared.txt")).unwrap(),
        "from-a\n"
    );
    assert!(isolated.exists());
    assert_eq!(
        std::fs::read_to_string(isolated.join("shared.txt")).unwrap(),
        "from-b\n"
    );
    let records = list_checkouts(&fx.storage, &fx.canon()).unwrap();
    assert_eq!(records[0].state, "preserved");
}

#[test]
fn cleanup_removes_only_integrated_clean_checkouts() {
    let fx = RepoFx::new();
    let live = grant_path(acquire_writers(&fx.storage, &req("writer-a", &fx.repo)).unwrap());
    let clean = grant_path(acquire_writers(&fx.storage, &req("writer-b", &fx.repo)).unwrap());
    write_and_commit(&live, "a.txt", "a\n", "a");
    write_and_commit(&clean, "b.txt", "b\n", "b");
    finish_owner(&fx.storage, "writer-a", true).unwrap();
    finish_owner(&fx.storage, "writer-b", true).unwrap();
    assert!(!clean.exists());

    let live = grant_path(acquire_writers(&fx.storage, &req("writer-c", &fx.repo)).unwrap());
    let dirty = grant_path(acquire_writers(&fx.storage, &req("writer-d", &fx.repo)).unwrap());
    write_and_commit(&live, "c.txt", "c\n", "c");
    std::fs::write(dirty.join("leftover.txt"), "dirty\n").unwrap();
    finish_owner(&fx.storage, "writer-c", true).unwrap();
    finish_owner(&fx.storage, "writer-d", true).unwrap();
    assert!(dirty.exists());
    assert_eq!(
        std::fs::read_to_string(dirty.join("leftover.txt")).unwrap(),
        "dirty\n"
    );

    let live = grant_path(acquire_writers(&fx.storage, &req("writer-e", &fx.repo)).unwrap());
    let failed = grant_path(acquire_writers(&fx.storage, &req("writer-f", &fx.repo)).unwrap());
    write_and_commit(&live, "e.txt", "e\n", "e");
    write_and_commit(&failed, "f.txt", "f\n", "f");
    finish_owner(&fx.storage, "writer-e", true).unwrap();
    finish_owner(&fx.storage, "writer-f", false).unwrap();
    assert!(failed.exists());
    assert!(!fx.repo.join("f.txt").exists());
}

#[test]
fn fresh_task_starts_from_current_state_not_stale_checkout() {
    let fx = RepoFx::new();
    let live = grant_path(acquire_writers(&fx.storage, &req("writer-a", &fx.repo)).unwrap());
    let isolated = grant_path(acquire_writers(&fx.storage, &req("writer-b", &fx.repo)).unwrap());
    write_and_commit(&live, "a.txt", "a\n", "a");
    write_and_commit(&isolated, "b.txt", "b\n", "b");
    finish_owner(&fx.storage, "writer-a", true).unwrap();
    finish_owner(&fx.storage, "writer-b", true).unwrap();
    let next = grant_path(acquire_writers(&fx.storage, &req("writer-c", &fx.repo)).unwrap());
    assert_eq!(
        std::fs::canonicalize(&next).unwrap(),
        std::fs::canonicalize(&fx.repo).unwrap()
    );
    assert!(next.join("a.txt").exists());
    assert!(next.join("b.txt").exists());
}

#[test]
fn claim_all_leases_together_or_defer_without_holding_partial() {
    let fx = RepoFx::new();
    let other = fx.repo.parent().unwrap().join("other");
    std::fs::create_dir_all(&other).unwrap();
    git(&other, &["init", "-b", "main"]);
    std::fs::write(other.join("README.md"), "other\n").unwrap();
    git(&other, &["add", "-A"]);
    git_commit(&other, "other");
    std::fs::write(other.join("dirty.txt"), "busy\n").unwrap();

    let _held = grant_path(acquire_writers(&fx.storage, &req("holder", &other)).unwrap());
    let outcome = acquire_writers(
        &fx.storage,
        &WriterRequest {
            space_id: None,
            owner_kind: "test".to_string(),
            owner_id: "multi".to_string(),
            run_id: Some("multi".to_string()),
            paths: vec![fx.repo.clone(), other.clone()],
        },
    )
    .unwrap();
    match outcome {
        AcquireOutcome::Deferred { .. } => {}
        AcquireOutcome::Granted { .. } => panic!("must defer when any path cannot be claimed"),
    }
    assert!(
        fx.storage
            .store()
            .list_git_leases_by_owner("multi")
            .unwrap()
            .iter()
            .all(|l| l.state != "held")
    );
}

#[test]
fn restart_releases_held_leases_and_preserves_isolated_checkouts() {
    let fx = RepoFx::new();
    let live = grant_path(acquire_writers(&fx.storage, &req("writer-a", &fx.repo)).unwrap());
    let isolated = grant_path(acquire_writers(&fx.storage, &req("writer-b", &fx.repo)).unwrap());
    write_and_commit(&isolated, "kept.txt", "keep\n", "isolated work");
    assert_eq!(
        std::fs::canonicalize(&live).unwrap(),
        std::fs::canonicalize(&fx.repo).unwrap()
    );

    let released = reconcile_interrupted_git(&fx.storage).unwrap();
    assert_eq!(released, 2);
    assert!(
        fx.storage
            .store()
            .list_all_held_git_leases()
            .unwrap()
            .is_empty()
    );
    assert!(isolated.exists());
    assert_eq!(
        std::fs::read_to_string(isolated.join("kept.txt")).unwrap(),
        "keep\n"
    );

    let next = grant_path(acquire_writers(&fx.storage, &req("writer-c", &fx.repo)).unwrap());
    assert_eq!(
        std::fs::canonicalize(&next).unwrap(),
        std::fs::canonicalize(&fx.repo).unwrap()
    );
}

#[test]
fn denied_push_is_not_reported_as_published() {
    let fx = RepoFx::new();
    let remote = fx._tmp.path().join("remote.git");
    git(
        fx._tmp.path(),
        &["init", "--bare", remote.to_str().unwrap()],
    );
    git(
        &fx.repo,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&fx.repo, &["push", "-u", "origin", "main"]);
    let hook = remote.join("hooks/pre-receive");
    std::fs::write(&hook, "#!/bin/sh\necho denied >&2\nexit 1\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let live = grant_path(acquire_writers(&fx.storage, &req("writer-a", &fx.repo)).unwrap());
    let isolated = grant_path(acquire_writers(&fx.storage, &req("writer-b", &fx.repo)).unwrap());
    write_and_commit(&isolated, "denied.txt", "local only\n", "isolated denied");
    finish_owner(&fx.storage, "writer-a", true).unwrap();
    let finished = finish_owner(&fx.storage, "writer-b", true).unwrap();
    assert_eq!(finished.remote_status, "rejected");
    assert!(!finished.published);
    assert!(fx.repo.join("denied.txt").exists());
    let _ = live;
}

#[test]
fn inactive_deferred_turn_is_dropped_without_spawning() {
    let fx = RepoFx::new();
    fx.storage
        .store()
        .insert_git_deferred(&GitDeferredRecord {
            id: "gdef_stale".to_string(),
            space_id: "space_missing".to_string(),
            owner_kind: "chat".to_string(),
            owner_id: "run_missing".to_string(),
            run_id: Some("run_missing".to_string()),
            thread_id: Some("thread_missing".to_string()),
            agent_id: Some("polvo".to_string()),
            text: Some("hello".to_string()),
            native_session_id: None,
            readonly_dir: Some("/tmp".to_string()),
            paths_json: serde_json::to_string(&vec![fx.repo.clone()]).unwrap(),
            reason: "busy".to_string(),
            created_at: "2026-12-19T00:00:00.000Z".to_string(),
        })
        .unwrap();

    resume_deferred_turns(
        fx.storage.clone(),
        EventHub::new(),
        Arc::new(ScriptedRuntime::new(0)),
        "space_missing",
    );

    assert!(
        fx.storage
            .store()
            .list_git_deferred(Some("space_missing"))
            .unwrap()
            .is_empty()
    );
    assert!(
        fx.storage
            .store()
            .list_all_held_git_leases()
            .unwrap()
            .is_empty()
    );
}
