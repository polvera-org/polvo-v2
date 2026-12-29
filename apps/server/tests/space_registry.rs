use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use polvo::spaces::fs::{SpaceFsError, create_file, delete_file, list_files, read_file, save_file};
use polvo::spaces::git::{
    ProjectRepoKind, checkpoint_space, detect_repo_kind, git_run,
    initialize_ordinary_folder_history, read_git_history,
};
use polvo::spaces::schema::{
    bootstrap_space, load_and_validate_space, promote_main_agent, remove_agent_yaml,
    stage_and_publish_agent,
};
use polvo::spaces::snapshot::build_launch_snapshot;
use polvo::types::CreateAgentRequest;
use tempfile::TempDir;

#[test]
fn offline_bootstrap_creates_single_polvo_and_rejects_nonempty() {
    let tmp = TempDir::new().unwrap();
    let space_dir = tmp.path().join("my-space");

    let boot = bootstrap_space(&space_dir, "My Space").unwrap();
    assert_eq!(boot.space_yaml.main_agent, "polvo".into());
    assert!(!boot.initial_commit.is_empty());

    let loaded = load_and_validate_space(&space_dir, &"local_s1".into()).unwrap();
    assert_eq!(loaded.agents.len(), 1);
    assert_eq!(loaded.agents[0].id, "polvo".into());
    assert!(loaded.agents[0].is_main);
    assert!(loaded.repairs.is_empty());
    assert!(loaded.diagnostics.is_empty());

    // Unrelated non-empty directory must be rejected untouched
    let nonempty = tmp.path().join("existing");
    std::fs::create_dir_all(&nonempty).unwrap();
    std::fs::write(nonempty.join("important.txt"), "keep me").unwrap();
    assert!(bootstrap_space(&nonempty, "Should Fail").is_err());
    assert_eq!(
        std::fs::read_to_string(nonempty.join("important.txt")).unwrap(),
        "keep me"
    );
    assert!(!nonempty.join("space.yaml").exists());
}

#[test]
fn main_agent_protection_promotion_and_deterministic_repair() {
    let tmp = TempDir::new().unwrap();
    let space_dir = tmp.path().join("s");
    bootstrap_space(&space_dir, "Main Test").unwrap();

    // Cannot delete main agent
    let err = remove_agent_yaml(&space_dir, &"polvo".into()).unwrap_err();
    assert!(matches!(err, SpaceFsError::MainAgentProtected));

    // Create specialist and promote it
    let ada = stage_and_publish_agent(
        &space_dir,
        &"local_s".into(),
        &CreateAgentRequest {
            name: "Ada".to_string(),
            role: Some("Engineer".to_string()),
            color: Some("#ad9df8".to_string()),
            shape: None,
            model: None,
            soul: Some("# Ada\nBuild cleanly.\n".to_string()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(ada.id, "ada".into());

    promote_main_agent(&space_dir, &"ada".into()).unwrap();
    let loaded = load_and_validate_space(&space_dir, &"local_s".into()).unwrap();
    assert_eq!(loaded.space_yaml.main_agent, "ada".into());
    assert_eq!(loaded.agents[0].id, "ada".into());
    assert!(loaded.agents[0].is_main);

    // Now ada is protected and former main polvo can be deleted
    assert!(matches!(
        remove_agent_yaml(&space_dir, &"ada".into()),
        Err(SpaceFsError::MainAgentProtected)
    ));
    remove_agent_yaml(&space_dir, &"polvo".into()).unwrap();

    // Corrupt main_agent reference -> deterministic repair picks first valid agent (ada)
    let sy_path = space_dir.join("space.yaml");
    let raw = std::fs::read_to_string(&sy_path).unwrap();
    std::fs::write(
        &sy_path,
        raw.replace("main_agent: ada", "main_agent: ghost"),
    )
    .unwrap();

    let repaired = load_and_validate_space(&space_dir, &"local_s".into()).unwrap();
    assert_eq!(repaired.space_yaml.main_agent, "ada".into());
    assert!(!repaired.repairs.is_empty());
}

#[test]
fn root_confined_files_revision_conflict_symlink_escape_and_invalid_yaml() {
    let tmp = TempDir::new().unwrap();
    let space_dir = tmp.path().join("s");
    bootstrap_space(&space_dir, "Files Test").unwrap();

    let bindings: HashMap<String, PathBuf> = HashMap::new();

    // Read wiki/index.md
    let read1 = read_file(&"s1".into(), &space_dir, &bindings, "wiki", "index.md").unwrap();
    let rev1 = read1.revision.clone();

    // External edit changes file on disk
    std::fs::write(space_dir.join("wiki/index.md"), "# External Edit\n").unwrap();

    // Stale save returns RevisionConflict with current revision and text, without clobbering
    let conflict = save_file(
        &"s1".into(),
        &space_dir,
        &bindings,
        "wiki",
        "index.md",
        "# My Draft\n",
        Some(&rev1),
    )
    .unwrap_err();

    match conflict {
        SpaceFsError::RevisionConflict {
            current_revision,
            current_text,
        } => {
            assert_ne!(current_revision, rev1);
            assert_eq!(current_text.as_deref(), Some("# External Edit\n"));
        }
        other => panic!("expected RevisionConflict, got {other:?}"),
    }
    assert_eq!(
        std::fs::read_to_string(space_dir.join("wiki/index.md")).unwrap(),
        "# External Edit\n"
    );

    // Path traversal rejected
    assert!(matches!(
        read_file(&"s1".into(), &space_dir, &bindings, "wiki", "../space.yaml"),
        Err(SpaceFsError::InvalidPath)
    ));
    assert!(matches!(
        read_file(&"s1".into(), &space_dir, &bindings, "wiki", ".git/HEAD"),
        Err(SpaceFsError::InvalidPath)
    ));

    // Symlink escape rejected
    #[cfg(unix)]
    {
        let outside = tmp.path().join("secret.txt");
        std::fs::write(&outside, "TOP_SECRET").unwrap();
        std::os::unix::fs::symlink(&outside, space_dir.join("wiki/escape.md")).unwrap();
        assert!(matches!(
            read_file(&"s1".into(), &space_dir, &bindings, "wiki", "escape.md"),
            Err(SpaceFsError::SymlinkEscape)
        ));
    }

    // External SOUL.md edit reads back immediately through load_and_validate_space
    std::fs::write(
        space_dir.join("agents/polvo/SOUL.md"),
        "# Polvo\nUpdated externally!\n",
    )
    .unwrap();
    let reloaded = load_and_validate_space(&space_dir, &"s1".into()).unwrap();
    assert!(reloaded.agents[0].soul.contains("Updated externally!"));

    // Invalid YAML reports diagnostic without blocking file browsing
    std::fs::create_dir_all(space_dir.join("agents/broken")).unwrap();
    std::fs::write(
        space_dir.join("agents/broken/agent.yaml"),
        "id: [unclosed\n",
    )
    .unwrap();
    let with_diag = load_and_validate_space(&space_dir, &"s1".into()).unwrap();
    assert!(
        with_diag
            .diagnostics
            .iter()
            .any(|d| d.file == "agents/broken/agent.yaml" && d.severity == "error")
    );

    // Settings that cannot be read are never replaced, even if the main agent is not known
    let space_yaml = space_dir.join("space.yaml");
    let settings = std::fs::read(&space_yaml).unwrap();
    std::fs::write(&space_yaml, "id: [").unwrap();
    std::fs::rename(space_dir.join("agents/polvo"), tmp.path().join("polvo")).unwrap();
    load_and_validate_space(&space_dir, &"s1".into()).unwrap();
    assert_eq!(std::fs::read_to_string(&space_yaml).unwrap(), "id: [");
    std::fs::remove_dir_all(space_dir.join("agents/polvo")).unwrap();
    std::fs::rename(tmp.path().join("polvo"), space_dir.join("agents/polvo")).unwrap();
    std::fs::write(&space_yaml, settings).unwrap();

    let entries = list_files(&space_dir, &bindings, None).unwrap();
    assert!(entries.iter().any(|e| e.full_path == "wiki/index.md"));

    // Create + delete file
    create_file(&"s1".into(), &space_dir, &bindings, "wiki", "temp.md", "hi").unwrap();
    delete_file(&space_dir, &bindings, "wiki", "temp.md").unwrap();
}

#[test]
fn listing_goes_on_while_folders_come_and_go() {
    let tmp = TempDir::new().unwrap();
    let space_dir = tmp.path().join("s");
    bootstrap_space(&space_dir, "Busy").unwrap();
    let project = tmp.path().join("app");
    std::fs::create_dir_all(project.join(".worktrees/fix")).unwrap();
    std::fs::write(project.join(".worktrees/fix/a.txt"), "a").unwrap();
    std::fs::write(project.join("real.md"), "real").unwrap();
    let bindings = HashMap::from([("app".to_string(), project.clone())]);

    #[cfg(unix)]
    {
        use std::os::unix::fs::{PermissionsExt, symlink};
        symlink("real.md", project.join("link.md")).unwrap();
        symlink(".", project.join("loop")).unwrap();
        symlink("/nowhere", project.join("broken")).unwrap();
        let locked = project.join("locked");
        std::fs::create_dir(&locked).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    }

    let done = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let busy = project.join(".worktrees/busy");
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                for i in 0..20 {
                    std::fs::create_dir_all(busy.join(format!("{i}/deep"))).unwrap();
                    std::fs::write(busy.join(format!("{i}/deep/f")), "x").unwrap();
                }
                std::fs::remove_dir_all(&busy).unwrap();
            }
        });
        let listings: Vec<_> = (0..300)
            .map(|_| list_files(&space_dir, &bindings, Some("projects")))
            .collect();
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        for listing in listings {
            let steady: Vec<_> = listing
                .unwrap()
                .into_iter()
                .map(|e| e.full_path)
                .filter(|p| !p.contains("/busy/"))
                .collect();
            assert_eq!(
                steady,
                ["projects/app/.worktrees/fix/a.txt", "projects/app/real.md"]
            );
        }
    });
    #[cfg(unix)]
    std::fs::remove_dir(project.join("locked")).unwrap();
}

#[test]
fn attach_ordinary_folder_dirty_git_repo_and_subfolder() {
    let tmp = TempDir::new().unwrap();

    // 1. Ordinary folder -> initializes local history in place, retrieves prior version
    let folder = tmp.path().join("notes-folder");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("doc.md"), "v1 content\n").unwrap();

    let probe = detect_repo_kind(&folder).unwrap();
    assert_eq!(probe.kind, ProjectRepoKind::OrdinaryFolder);
    let baseline = initialize_ordinary_folder_history(&folder).unwrap();
    assert!(baseline.is_some());

    std::fs::write(folder.join("doc.md"), "v2 content\n").unwrap();
    checkpoint_space(&folder, "user", "Update doc", Some(&["doc.md"])).unwrap();
    let hist =
        read_git_history(&folder, &"s1".into(), Some("notes"), "ordinary_folder", 10).unwrap();
    assert!(hist.commits.len() >= 2);
    let prev = git_run(&folder, &["show", "HEAD~1:doc.md"]).unwrap();
    assert_eq!(prev, "v1 content\n");

    // 2. Dirty existing Git repo -> preserves user staging area when checkpointing app-owned file
    let repo = tmp.path().join("existing-repo");
    std::fs::create_dir_all(&repo).unwrap();
    git_run(&repo, &["init", "-b", "feature/demo"]).unwrap();
    std::fs::write(repo.join("base.txt"), "base\n").unwrap();
    checkpoint_space(&repo, "dev", "Initial", None).unwrap();

    // User stages an unrelated file
    std::fs::write(repo.join("user-staged.txt"), "wip\n").unwrap();
    git_run(&repo, &["add", "user-staged.txt"]).unwrap();

    // Polvo writes and checkpoints ONLY app-owned file
    std::fs::write(repo.join("app-doc.md"), "generated\n").unwrap();
    checkpoint_space(&repo, "polvo", "Add app doc", Some(&["app-doc.md"])).unwrap();

    // Verify user-staged.txt is STILL staged and was NOT swept into Polvo's commit!
    let still_staged = git_run(&repo, &["diff", "--cached", "--name-only"]).unwrap();
    assert_eq!(still_staged.trim(), "user-staged.txt");
    let last_commit_files = git_run(&repo, &["show", "--pretty=", "--name-only", "HEAD"]).unwrap();
    assert!(last_commit_files.contains("app-doc.md"));
    assert!(!last_commit_files.contains("user-staged.txt"));

    // 3. Subfolder inside existing repo -> recognized as Subfolder, never creates nested .git
    let sub = repo.join("packages/sub");
    std::fs::create_dir_all(&sub).unwrap();
    let sub_probe = detect_repo_kind(&sub).unwrap();
    assert!(matches!(sub_probe.kind, ProjectRepoKind::Subfolder { .. }));
    assert!(initialize_ordinary_folder_history(&sub).unwrap().is_none());
    assert!(!sub.join(".git").exists());

    // 4. Merge in progress pauses checkpoints cleanly
    std::fs::write(
        repo.join(".git/MERGE_HEAD"),
        "0000000000000000000000000000000000000000\n",
    )
    .unwrap();
    assert!(checkpoint_space(&repo, "polvo", "Should pause", None).is_err());
    let paused_hist = read_git_history(&repo, &"s1".into(), Some("repo"), "git_repo", 5).unwrap();
    assert!(paused_hist.paused);
    std::fs::remove_file(repo.join(".git/MERGE_HEAD")).unwrap();
}

#[test]
fn launch_snapshot_reports_missing_bindings_and_allows_wiki_only() {
    let tmp = TempDir::new().unwrap();
    let space_dir = tmp.path().join("s");
    bootstrap_space(&space_dir, "Snap Test").unwrap();

    let bindings = HashMap::new();
    let creds = HashSet::new();

    // Wiki-only agent with no assigned projects has zero missing bindings
    let snap = build_launch_snapshot(&space_dir, &"s1".into(), &"polvo".into(), &bindings, &creds)
        .unwrap();
    assert!(snap.missing_bindings.is_empty());
    assert!(snap.projects.is_empty());
    assert_eq!(snap.skills, ["starter"]);
}

#[test]
fn a_file_that_is_not_text_is_never_saved_over() {
    let tmp = TempDir::new().unwrap();
    let space_dir = tmp.path().join("s");
    bootstrap_space(&space_dir, "Files Test").unwrap();
    let bindings: HashMap<String, PathBuf> = HashMap::new();

    // Text up to the 8 KiB mark, then a character cut in half by a byte that is not UTF-8.
    let mut cut = "a".repeat(9000).into_bytes();
    cut.extend([0xC3, 0x28]);
    let big = "a".repeat(3 * 1024 * 1024);
    for (name, bytes) in [("cut.md", cut), ("big.md", big.into_bytes())] {
        std::fs::write(space_dir.join("wiki").join(name), &bytes).unwrap();
        let read = read_file(&"s1".into(), &space_dir, &bindings, "wiki", name).unwrap();
        assert!(read.is_binary && read.text.is_none(), "{name}");
        let saved = save_file(
            &"s1".into(),
            &space_dir,
            &bindings,
            "wiki",
            name,
            "",
            Some(&read.revision),
        );
        assert!(matches!(saved, Err(SpaceFsError::NotText)), "{name}");
        assert_eq!(
            std::fs::read(space_dir.join("wiki").join(name)).unwrap(),
            bytes
        );
    }
}
