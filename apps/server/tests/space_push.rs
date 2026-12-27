//! `git push` to a space over the hub's address: taken under one rule, or refused before a file
//! changes.

mod support;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use polvo::spaces::git::{checkpoint_space, git_run};
use polvo::spaces::lock::lock_agent_files;
use polvo::spaces::snapshot::build_launch_snapshot;
use reqwest::{Client, Method, StatusCode, header};
use support::hub::pass;
use support::space_git::{Computer, Setup, answer, basic, fails, works, write_program};
use support::wait_until;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Runs a Git command in a clone, as the owner.
fn git(clone: &Path, args: &[&str]) -> String {
    let who = [
        "-c",
        "user.name=Owner",
        "-c",
        "user.email=o@o",
        "-c",
        "commit.gpgSign=false",
    ];
    git_run(clone, &[&who[..], args].concat()).unwrap()
}

fn write(folder: &Path, path: &str, text: &str) {
    let path = folder.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(folder: &Path, path: &str) -> String {
    std::fs::read_to_string(folder.join(path)).unwrap()
}

/// Commits everything in a clone, ignored files too.
fn commit_all(clone: &Path) {
    git(clone, &["add", "--all", "--force"]);
    git(clone, &["commit", "-m", "Mine"]);
}

/// Writes a folder that `git add` does not make, and gives its id. Git checks no name here.
fn tree(clone: &Path, entries: String) -> String {
    let list = clone.join(".git/list");
    std::fs::write(&list, entries).unwrap();
    let make = format!("git mktree --missing < '{}'", list.display());
    let made = std::process::Command::new("sh")
        .args(["-c", &make])
        .current_dir(clone)
        .output()
        .unwrap();
    works(&made).trim().to_string()
}

/// Commits the folder `wiki` in place of the one of the clone, and moves `main` there.
fn commit_wiki(clone: &Path, wiki: &str, parents: &[&str]) {
    let root = git(clone, &["ls-tree", "origin/main"]);
    let root = root.lines().map(|line| match line.ends_with("\twiki") {
        true => format!("040000 tree {wiki}\twiki\n"),
        false => format!("{line}\n"),
    });
    let root = tree(clone, root.collect());
    let parents = parents.iter().flat_map(|parent| ["-p", parent]);
    let commit: Vec<_> = ["commit-tree", &root, "-m", "x"]
        .into_iter()
        .chain(parents)
        .collect();
    let commit = git(clone, &commit);
    git(clone, &["update-ref", "refs/heads/main", commit.trim()]);
}

/// A pack of just these objects, one id on a line.
fn pack(clone: &Path, ids: String) -> Vec<u8> {
    let list = clone.join(".git/list");
    std::fs::write(&list, ids).unwrap();
    let pack = format!("git pack-objects --stdout -q < '{}'", list.display());
    let pack = std::process::Command::new("sh")
        .args(["-c", &pack])
        .current_dir(clone)
        .output()
        .unwrap();
    works(&pack);
    pack.stdout
}

/// The files of the space, without Git's own.
fn files(space: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut folders = vec![space.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.ends_with(".git") {
                continue;
            } else if path.is_dir() && !path.is_symlink() {
                folders.push(path);
            } else {
                files.insert(path.clone(), std::fs::read(&path).unwrap_or_default());
            }
        }
    }
    files
}

impl Setup {
    async fn push(&self, clone: &Path) -> std::process::Output {
        self.arm.git_in(clone, &["push", "origin", "main"]).await
    }

    /// Has the clone run `script` after it has asked the hub and before it sends its commits.
    fn during_the_push(&self, clone: &Path, script: &str) {
        let script = format!("cd '{}' && {script}", self.space.display());
        write_program(&clone.join(".git/hooks/pre-push"), &script);
    }

    /// The commit, the files and what Git says of them are one, and nothing is left behind.
    fn is_whole(&self) {
        let status = git_run(&self.space, &["status", "--porcelain"]).unwrap();
        assert_eq!(status, "");
        git_run(&self.space, &["fsck", "--strict"]).unwrap();
        let git = self.space.join(".git");
        for lock in ["index.lock", "HEAD.lock", "refs/heads/main.lock"] {
            assert!(!git.join(lock).exists(), "{lock}");
        }
        let staged = std::fs::read_dir(git.join("polvo-push"));
        assert_eq!(staged.map_or(0, |entries| entries.count()), 0);
        for (path, text) in files(&self.space) {
            let text = String::from_utf8_lossy(&text);
            assert!(!text.contains("<<<<<<<"), "{}", path.display());
        }
        self.keeps_no_push();
    }

    fn keeps_no_push(&self) {
        let pushes = self.hub.data.path().join("pushes");
        let left = std::fs::read_dir(pushes).map_or(0, |entries| entries.count());
        assert_eq!(left, 0);
    }

    /// Pushes `commit` with a pack that `git` would not send.
    async fn refuses_pack(&self, commit: &str, pack: &[u8]) -> bool {
        let (main, commit) = (self.commit(), commit.trim());
        let line = format!("{} {commit} refs/heads/main\0report-status\n", main.trim());
        let mut body = format!("{:04x}{line}0000", line.len() + 4).into_bytes();
        body.extend(pack);
        let request = Client::new()
            .post(format!("{}/git-receive-pack", self.address()))
            .header(header::AUTHORIZATION, basic(&self.token));
        let (status, _, said) = answer(request.body(body)).await;
        println!("{status} {said}");
        status == StatusCode::OK && said.contains("which is not on main")
    }

    /// Pushes `main` of the clone, which must be refused with `sentence` and change nothing.
    async fn refuses(&self, clone: &Path, sentence: &str) {
        let (commit, before) = (self.commit(), files(&self.space));
        let said = fails(&self.push(clone).await);
        assert!(said.contains(sentence), "{sentence:?} is not in {said}");
        let data = self.hub.data.path().to_string_lossy();
        assert!(!said.contains(&*data) && !said.contains(&self.token));
        assert_eq!(self.commit(), commit, "{said}");
        assert_eq!(files(&self.space), before, "{said}");
        self.keeps_no_push();
    }
}

#[tokio::test]
async fn a_push_changes_the_files_and_pages_and_the_search_notice() {
    let setup = Setup::new().await;
    let clone = setup.clone().await;
    let events = format!("{}/api/v1/spaces/{}/events", setup.hub.url, setup.space_id);
    let mut events = Client::new()
        .get(events)
        .bearer_auth(&setup.hub.install_key)
        .send()
        .await
        .unwrap();
    let mut heard = String::new();
    // The watch starts with the page; it says nothing of what changed before it was ready.
    tokio::time::sleep(Duration::from_secs(1)).await;

    write(
        &clone,
        "wiki/deep/note.md",
        "# Pushed\n\nA rare word: xylophone.\n",
    );
    write(&clone, "wiki/index.md", "# Mine\n");
    write(&clone, "skills/starter/run.sh", "echo hi\n");
    git(&clone, &["add", "--chmod=+x", "skills/starter/run.sh"]);
    commit_all(&clone);
    let taken = setup.push(&clone).await;
    works(&taken);
    let said = String::from_utf8_lossy(&taken.stderr);
    assert!(!said.contains("remote:"), "{said}");

    assert_eq!(setup.commit(), git(&clone, &["rev-parse", "HEAD"]));
    assert_eq!(read(&setup.space, "wiki/index.md"), "# Mine\n");
    assert!(read(&setup.space, "wiki/deep/note.md").contains("xylophone"));
    setup.is_whole();
    while !heard.contains("files.changed") {
        let part = tokio::time::timeout(Duration::from_secs(10), events.chunk());
        let part = part.await.expect("files.changed").unwrap().unwrap();
        heard += &String::from_utf8_lossy(&part);
    }
    let space = format!("/spaces/{}", setup.space_id);
    let found = format!("{space}/wiki/search?q=xylophone");
    let (_, found) = setup.hub.owner(Method::GET, &found).await;
    assert!(found.to_string().contains("deep/note.md"), "{found}");
    let (_, history) = setup
        .hub
        .owner(Method::GET, &format!("{space}/history"))
        .await;
    assert!(
        history.to_string().contains("\"author\":\"Owner\""),
        "{history}"
    );
}

#[tokio::test]
async fn a_push_that_does_not_continue_is_refused_until_he_pulled() {
    let setup = Setup::new().await;
    let clone = setup.clone().await;
    write(&setup.space, "wiki/index.md", "from the agent\n");
    setup.end_turn();
    write(&clone, "wiki/index.md", "from the owner\n");
    commit_all(&clone);
    setup.refuses(&clone, "fetch first").await;

    fails(&setup.arm.git_in(&clone, &["pull", "--no-rebase"]).await);
    assert!(read(&clone, "wiki/index.md").contains("<<<<<<<"));
    write(&clone, "wiki/index.md", "from both\n");
    commit_all(&clone);
    works(&setup.push(&clone).await);
    assert_eq!(read(&setup.space, "wiki/index.md"), "from both\n");
    setup.is_whole();
}

#[tokio::test]
async fn all_that_is_uncommitted_is_committed_first() {
    let setup = Setup::new().await;
    let clone = setup.clone().await;
    for path in [
        "wiki/index.md",
        "wiki/new.md",
        "tasks/a/a.md",
        "skills/starter/SKILL.md",
        "by-hand.txt",
    ] {
        write(&setup.space, path, "on the hub\n");
    }
    write(&clone, "wiki/mine.md", "mine\n");
    commit_all(&clone);
    let said = fails(&setup.push(&clone).await);
    assert!(said.contains("fetch first"), "{said}");
    setup.is_whole();

    works(&setup.arm.git_in(&clone, &["pull", "--rebase"]).await);
    assert_eq!(read(&clone, "by-hand.txt"), "on the hub\n");
    works(&setup.push(&clone).await);
    assert_eq!(read(&setup.space, "wiki/index.md"), "on the hub\n");
    assert_eq!(read(&setup.space, "wiki/mine.md"), "mine\n");
    setup.is_whole();
}

#[tokio::test]
async fn staged_changes_that_were_taken_back_stop_no_push() {
    let setup = Setup::new().await;
    let clone = setup.clone().await;
    let old = read(&setup.space, "wiki/index.md");
    write(&setup.space, "wiki/index.md", "Changed\n");
    write(&setup.space, "wiki/new.md", "New\n");
    git_run(&setup.space, &["add", "--all"]).unwrap();
    write(&setup.space, "wiki/index.md", &old);
    std::fs::remove_file(setup.space.join("wiki/new.md")).unwrap();
    write(&clone, "wiki/mine.md", "Mine\n");
    commit_all(&clone);
    works(&setup.push(&clone).await);
    assert_eq!(read(&setup.space, "wiki/mine.md"), "Mine\n");
    setup.is_whole();
}

/// What an agent does between the hub's commit and the arrival of the push.
#[tokio::test]
async fn what_an_agent_writes_during_a_push_is_never_lost() {
    let setup = Setup::new().await;
    let clone = setup.clone().await;
    let commit = "git -c user.name=a -c user.email=a@a commit -qm Turn -- wiki";
    for (script, path, sentence) in [
        (
            "echo agent > wiki/index.md",
            "wiki/index.md",
            "wiki/index.md was changed on the hub during your push. Pull, then push again: git pull --rebase && git push",
        ),
        (
            "echo agent > wiki/mine.md",
            "wiki/mine.md",
            "The hub has its own wiki/mine.md",
        ),
        (
            "echo agent > wiki/mine.tmp",
            "wiki/mine.tmp",
            "a .gitignore names it",
        ),
        (
            "rm -rf wiki/way && echo agent > wiki/way",
            "wiki/way",
            "The hub has its own wiki/way",
        ),
        (
            "mkdir -p wiki/folder && echo agent > wiki/folder/x.tmp",
            "wiki/folder/x.tmp",
            "The hub has its own wiki/folder/x.tmp",
        ),
        (
            &format!("echo agent > wiki/index.md && {commit}"),
            "wiki/index.md",
            "The hub has a newer commit. Pull, then push again: git pull --rebase && git push",
        ),
    ] {
        let start = git(&clone, &["rev-parse", "HEAD"]);
        for path in [
            "wiki/mine.md",
            "wiki/mine.tmp",
            "wiki/way/mine.md",
            "wiki/folder",
        ] {
            write(&clone, path, "mine\n");
        }
        commit_all(&clone);
        setup.during_the_push(&clone, script);
        let before = setup.commit();
        let said = fails(&setup.push(&clone).await);
        assert!(said.contains(sentence), "{script}: {said}");
        assert_eq!(read(&setup.space, path), "agent\n", "{script}");
        if script.contains("commit") {
            assert_eq!(
                git_run(&setup.space, &["rev-parse", "HEAD^"]).unwrap(),
                before
            );
        } else {
            assert_eq!(setup.commit(), before, "{script}");
        }
        assert!(
            !said.contains(&*setup.hub.data.path().to_string_lossy()),
            "{said}"
        );
        // As it was, for the next one.
        setup.during_the_push(&clone, "true");
        git(&clone, &["reset", "--hard", start.trim()]);
        git_run(&setup.space, &["reset", "--hard", start.trim()]).unwrap();
        git_run(&setup.space, &["clean", "-fdxq"]).unwrap();
    }

    // A file that the push does not touch stands in no one's way.
    write(&clone, "wiki/mine.md", "mine\n");
    commit_all(&clone);
    setup.during_the_push(&clone, "echo agent > wiki/other.md");
    works(&setup.push(&clone).await);
    assert_eq!(read(&setup.space, "wiki/other.md"), "agent\n");
    setup.end_turn();
    assert_eq!(read(&setup.space, "wiki/mine.md"), "mine\n");
    setup.is_whole();
}

#[tokio::test]
async fn an_unfinished_merge_on_the_hub_takes_no_push() {
    let setup = Setup::new().await;
    let clone = setup.clone().await;
    write(&clone, "wiki/mine.md", "mine\n");
    commit_all(&clone);
    let mark = setup.space.join(".git/MERGE_HEAD");
    std::fs::write(&mark, setup.commit()).unwrap();
    setup
        .refuses(&clone, "A merge or a rebase is unfinished")
        .await;
    std::fs::remove_file(&mark).unwrap();
    setup.during_the_push(&clone, "cp .git/refs/heads/main .git/MERGE_HEAD");
    setup
        .refuses(&clone, "A merge or a rebase is unfinished")
        .await;
}

/// Only by hand: Polvo never cuts off a history.
#[tokio::test]
async fn a_space_without_its_whole_history_takes_no_push() {
    let setup = Setup::new().await;
    write(&setup.space, "wiki/index.md", "second\n");
    setup.end_turn();
    let clone = setup.clone().await;
    write(&clone, "wiki/mine.md", "mine\n");
    commit_all(&clone);
    let gone = git_run(&setup.space, &["rev-parse", "HEAD^"]).unwrap();
    std::fs::write(setup.space.join(".git/shallow"), setup.commit()).unwrap();
    let (folder, file) = gone.trim().split_at(2);
    let gone = setup.space.join(".git/objects").join(folder).join(file);
    std::fs::remove_file(gone).unwrap();
    setup.refuses(&clone, "git fetch --unshallow").await;
}

/// A turn that writes and commits all the time, beside two computers that push all the time.
#[tokio::test(flavor = "multi_thread")]
async fn a_writing_turn_and_two_clones_lose_nothing() {
    let setup = Setup::new().await;
    let second = Computer::new(&setup.token);
    let first = setup.clone().await;
    works(&second.git(&["clone", &setup.address(), "clone"]).await);
    let space = setup.space.clone();
    let turns = tokio::task::spawn_blocking(move || {
        for n in 0..60 {
            let log = space.join("wiki/log.md");
            let so_far = std::fs::read_to_string(&log).unwrap_or_default();
            std::fs::write(&log, format!("{so_far}agent {n}\n")).unwrap();
            write(&space, &format!("wiki/agent-{n}.md"), "agent\n");
            std::thread::sleep(Duration::from_millis(30));
            // As at the end of a turn: first its own files, then the shared ones.
            {
                let _guard = lock_agent_files(&space);
                write(&space, "agents/polvo/MEMORY.md", &format!("agent {n}\n"));
                let own = ["agents/polvo/MEMORY.md"];
                checkpoint_space(&space, "polvo", "Save", Some(&own)).unwrap();
            }
            checkpoint_space(&space, "polvo", "Wiki", Some(&["wiki"])).unwrap();
        }
    });
    let pushes = async |computer: &Computer, clone: PathBuf, name: &str| {
        for n in 0..5 {
            write(&clone, &format!("wiki/{name}-{n}.md"), "owner\n");
            commit_all(&clone);
            let mut tries = 0;
            loop {
                let pull = ["pull", "--rebase"];
                works(&computer.git_in(&clone, &pull).await);
                if computer.git_in(&clone, &["push"]).await.status.success() {
                    break;
                }
                tries += 1;
                assert!(tries < 200, "a push is never taken");
            }
        }
    };
    let second_clone = second.home.path().join("clone");
    tokio::join!(
        pushes(&setup.arm, first, "first"),
        pushes(&second, second_clone, "second")
    );
    turns.await.unwrap();

    for n in 0..60 {
        assert_eq!(read(&setup.space, &format!("wiki/agent-{n}.md")), "agent\n");
    }
    for n in 0..5 {
        for name in ["first", "second"] {
            assert_eq!(
                read(&setup.space, &format!("wiki/{name}-{n}.md")),
                "owner\n"
            );
        }
    }
    let log: String = (0..60).map(|n| format!("agent {n}\n")).collect();
    assert_eq!(read(&setup.space, "wiki/log.md"), log);
    assert_eq!(read(&setup.space, "agents/polvo/MEMORY.md"), "agent 59\n");
    setup.is_whole();
}

#[tokio::test]
async fn what_a_push_may_not_bring_is_refused_before_a_file_changes() {
    let setup = Setup::new().await;
    for (path, text) in [("wiki/way/a.md", "a\n"), ("tasks/a/a.md", "a\n")] {
        write(&setup.space, path, text);
    }
    checkpoint_space(&setup.space, "ada", "More", None).unwrap();
    let clone = setup.clone().await;
    let yaml = "agents/polvo/agent.yaml";
    let set = |path: &'static str| {
        move |clone: &Path| {
            write(clone, path, "network: true\n");
            commit_all(clone);
        }
    };
    let link = |path: &'static str, to: &'static str| {
        move |clone: &Path| {
            let _ = std::fs::remove_dir_all(clone.join(path));
            std::os::unix::fs::symlink(to, clone.join(path)).unwrap();
            commit_all(clone);
        }
    };
    let remove = |path: &'static str| {
        move |clone: &Path| {
            git(clone, &["rm", "-r", path]);
            git(clone, &["commit", "-m", "Gone"]);
        }
    };
    type Case<'a> = (&'a str, &'a str, Box<dyn Fn(&Path) + 'a>);
    let cases: Vec<Case> = vec![
        (
            "agent.yaml",
            "A push cannot change agents/polvo/agent.yaml",
            Box::new(set(yaml)),
        ),
        (
            "in other letters",
            "A push cannot change agents/polvo/Agent.YAML",
            Box::new(set("agents/polvo/Agent.YAML")),
        ),
        (
            "a long s",
            "A push cannot change \u{17f}pace.yaml",
            Box::new(set("\u{17f}pace.yaml")),
        ),
        (
            "SOUL.md",
            "A push cannot change agents/polvo/SOUL.md",
            Box::new(set("agents/polvo/SOUL.md")),
        ),
        (
            "space.yaml",
            "A push cannot change space.yaml",
            Box::new(set("space.yaml")),
        ),
        (
            "a submodule's program",
            "disallowed submodule update setting",
            Box::new(|clone| {
                let program = "[submodule \"x\"]\n\tpath = x\n\turl = x\n\tupdate = !touch ran\n";
                write(clone, ".gitmodules", program);
                commit_all(clone);
            }),
        ),
        (
            "attributes",
            "A push cannot change wiki/.gitattributes",
            Box::new(set("wiki/.gitattributes")),
        ),
        (
            "ignore rules of the space",
            "A push cannot change .gitignore",
            Box::new(set(".gitignore")),
        ),
        (
            "ignore rules of a folder",
            "A push cannot change wiki/deep/.gitignore",
            Box::new(set("wiki/deep/.gitignore")),
        ),
        (
            "a new agent",
            "A push cannot change agents/spy/agent.yaml",
            Box::new(set("agents/spy/agent.yaml")),
        ),
        (
            "a new agent's folder",
            "There is no agent spy on the hub",
            Box::new(set("agents/spy/MEMORY.md")),
        ),
        (
            "a deleted agent",
            "A push cannot change agents/polvo/",
            Box::new(remove("agents/polvo")),
        ),
        (
            "a file for a folder",
            "A push cannot change tasks",
            Box::new(|clone| {
                std::fs::remove_dir_all(clone.join("tasks")).unwrap();
                set("tasks")(clone);
            }),
        ),
        (
            "a file for the folder of the projects",
            "A push cannot change projects",
            Box::new(|clone| {
                std::fs::remove_dir_all(clone.join("projects")).unwrap();
                set("projects")(clone);
            }),
        ),
        (
            "a file for the memory of an agent",
            "A push cannot change agents/polvo/memory",
            Box::new(|clone| {
                std::fs::remove_dir_all(clone.join("agents/polvo/memory")).unwrap();
                set("agents/polvo/memory")(clone);
            }),
        ),
        (
            "a file for the skills of an agent",
            "A push cannot change agents/polvo/skills",
            Box::new(set("agents/polvo/skills")),
        ),
        (
            "a file for the drafts of an agent",
            "A push cannot change agents/polvo/drafts",
            Box::new(set("agents/polvo/drafts")),
        ),
        (
            "a file for the log of an agent",
            "A push cannot change agents/polvo/log",
            Box::new(set("agents/polvo/log")),
        ),
        (
            "a file for the deliverables of an agent",
            "A push cannot change agents/polvo/deliverables",
            Box::new(set("agents/polvo/deliverables")),
        ),
        (
            "a file for the folder of a later agent",
            "A push cannot change agents/spy",
            Box::new(set("agents/spy")),
        ),
        (
            "a file for the folder of unfinished files",
            "A push cannot change .polvo-tmp",
            Box::new(set(".polvo-tmp")),
        ),
        (
            "a rename",
            "A push cannot change agents/polvo/agent.yaml",
            Box::new(|clone| {
                git(clone, &["mv", yaml, "wiki/agent.yaml"]);
                git(clone, &["commit", "-m", "Move"]);
            }),
        ),
        (
            "the second commit",
            "A push cannot change space.yaml",
            Box::new(|clone| {
                set("wiki/fine.md")(clone);
                set("space.yaml")(clone);
            }),
        ),
        (
            "taken back later",
            "A push cannot change space.yaml",
            Box::new(|clone| {
                set("space.yaml")(clone);
                git(clone, &["revert", "--no-edit", "HEAD"]);
            }),
        ),
        (
            "a link taken back later",
            "A push cannot bring a link",
            Box::new(|clone| {
                link("wiki/root", "/")(clone);
                git(clone, &["revert", "--no-edit", "HEAD"]);
            }),
        ),
        (
            "a merge",
            "A push cannot change space.yaml",
            Box::new(|clone| {
                git(clone, &["checkout", "-B", "side"]);
                set("wiki/side.md")(clone);
                git(clone, &["checkout", "main"]);
                set("wiki/main.md")(clone);
                git(clone, &["merge", "--no-commit", "side"]);
                set("space.yaml")(clone);
            }),
        ),
        (
            "a link",
            "A push cannot bring a link",
            Box::new(link("wiki", "/")),
        ),
        (
            "a link in agents",
            "A push cannot bring a link",
            Box::new(link(
                "agents/polvo/memory/key.md",
                "../../../../../secret.key",
            )),
        ),
        (
            "a link in skills",
            "A push cannot bring a link",
            Box::new(link("skills/starter/key", "../../../secret.key")),
        ),
        (
            "a submodule",
            "A push cannot bring a link or a submodule",
            Box::new(|clone| {
                let head = git(clone, &["rev-parse", "HEAD"]);
                let entry = format!("160000,{},wiki/sub", head.trim());
                git(clone, &["update-index", "--add", "--cacheinfo", &entry]);
                git(clone, &["commit", "-m", "Sub"]);
            }),
        ),
        (
            "a name in other letters",
            "differs from another name only in",
            Box::new(set("wiki/INDEX.md")),
        ),
        (
            "a folder in other letters",
            "differs from another name only in",
            Box::new(set("Wiki/new.md")),
        ),
        (
            "two new names",
            "differs from another name only in",
            Box::new(|clone| {
                write(clone, "wiki/new.md", "a\n");
                set("wiki/New.md")(clone);
            }),
        ),
    ];
    let start = setup.commit();
    for (what, sentence, make) in &cases {
        println!("{what}");
        git(&clone, &["checkout", "-B", "main", start.trim()]);
        git(&clone, &["reset", "--hard", start.trim()]);
        make(&clone);
        setup.refuses(&clone, sentence).await;
    }
    setup.is_whole();
}

/// Such a file can be on the hub from before pushes were checked, or by hand.
#[tokio::test]
async fn a_push_removes_a_file_that_is_in_the_place_of_a_folder() {
    let setup = Setup::new().await;
    let turn_starts = || {
        let (space_id, agent) = (setup.space_id.as_str().into(), "polvo".into());
        let (projects, keys) = (HashMap::new(), HashSet::new());
        build_launch_snapshot(&setup.space, &space_id, &agent, &projects, &keys).is_ok()
    };
    let memory = "agents/polvo/memory";
    std::fs::remove_dir_all(setup.space.join(memory)).unwrap();
    let others = [
        "agents/README.md",
        "agents/polvo/skills",
        "agents/polvo/drafts",
    ];
    for path in [&others[..], &[memory]].concat() {
        write(&setup.space, path, "in the way\n");
    }
    checkpoint_space(&setup.space, "ada", "By hand", None).unwrap();
    assert!(!turn_starts());

    let clone = setup.clone().await;
    write(&clone, memory, "still in the way\n");
    commit_all(&clone);
    let sentence = "A push cannot change agents/polvo/memory";
    setup.refuses(&clone, sentence).await;

    git(&clone, &["reset", "--hard", "origin/main"]);
    git(&clone, &[&["rm", memory], &others[..]].concat());
    write(&clone, "agents/polvo/memory/note.md", "mine\n");
    commit_all(&clone);
    works(&setup.push(&clone).await);
    assert!(turn_starts());
    assert_eq!(read(&setup.space, "agents/polvo/memory/note.md"), "mine\n");
    assert!(!setup.space.join("agents/README.md").exists());
    setup.is_whole();
}

/// Names that `git add` does not take, so the trees are written by hand.
#[tokio::test]
async fn a_path_that_leads_into_git_or_out_of_the_space_is_refused() {
    let setup = Setup::new().await;
    let clone = setup.clone().await;
    let note = git(&clone, &["rev-parse", "HEAD:wiki/index.md"]);
    for name in [
        ".git",
        ".GIT",
        ".git ",
        ".git.",
        "git~1",
        ".g\u{200c}it",
        "..",
    ] {
        let config = tree(&clone, format!("100644 blob {}\tconfig\n", note.trim()));
        let wiki = tree(&clone, format!("040000 tree {config}\t{name}\n"));
        commit_wiki(&clone, &wiki, &["origin/main"]);
        println!("{name:?}");
        setup.refuses(&clone, "remote rejected").await;
    }
    setup.is_whole();
}

/// A few folders that repeat one another stand for more paths than any computer can list.
#[tokio::test]
async fn a_small_push_that_stands_for_endless_paths_is_refused() {
    let setup = Setup::new().await;
    let clone = setup.clone().await;
    let file = git(&clone, &["rev-parse", "HEAD:wiki/index.md"]);
    let files = (0..100).map(|n| format!("100644 blob {}\t{n:02}\n", file.trim()));
    let files = tree(&clone, files.collect());
    // Git lists no path at all for folders without a file.
    for lowest in [files, tree(&clone, String::new())] {
        let mut wiki = lowest;
        for _ in 0..5 {
            let folders = (0..100).map(|n| format!("040000 tree {wiki}\t{n:02}\n"));
            wiki = tree(&clone, folders.collect());
        }
        commit_wiki(&clone, &wiki, &["origin/main"]);
        let sentence =
            "more than 100000 files and folders. What the hub has in this space counts too";
        let refused = setup.refuses(&clone, sentence);
        let refused = tokio::time::timeout(Duration::from_secs(60), refused);
        refused.await.expect("an answer");
        // Also when the next commit takes it back.
        let bomb = git(&clone, &["rev-parse", "HEAD"]);
        let wiki = git(&clone, &["rev-parse", "origin/main:wiki"]);
        commit_wiki(&clone, wiki.trim(), &[bomb.trim()]);
        let refused = setup.refuses(&clone, sentence);
        let refused = tokio::time::timeout(Duration::from_secs(60), refused);
        refused.await.expect("an answer");
    }
    setup.is_whole();
}

#[tokio::test]
async fn a_push_of_very_many_commits_is_refused_and_a_part_of_it_is_taken() {
    let setup = Setup::new().await;
    let clone = setup.clone().await;
    let root = git(&clone, &["rev-parse", "HEAD^{tree}"]);
    let mut commit = git(&clone, &["rev-parse", "HEAD"]);
    for _ in 0..101 {
        let next = ["commit-tree", root.trim(), "-p", commit.trim(), "-m", "x"];
        commit = git(&clone, &next);
    }
    git(&clone, &["update-ref", "refs/heads/main", commit.trim()]);
    setup.refuses(&clone, "more than 100 commits").await;
    let part = ["push", "origin", "main~50:main"];
    works(&setup.arm.git_in(&clone, &part).await);
    works(&setup.push(&clone).await);
    setup.is_whole();
}

/// For a merge Git holds every changed path once for each parent, and the same parent can stand in a
/// commit any number of times: a push of a few KB would take all the memory of the hub.
#[tokio::test]
async fn a_commit_with_very_many_parents_is_refused() {
    let setup = Setup::new().await;
    let clone = setup.clone().await;
    let wiki = git(&clone, &["rev-parse", "HEAD:wiki"]);
    let root = git(&clone, &["rev-parse", "HEAD^{tree}"]);
    let sides: Vec<_> = (0..17)
        .map(|side| {
            let message = format!("Side {side}");
            let commit = ["commit-tree", root.trim(), "-p", "HEAD", "-m", &message];
            git(&clone, &commit).trim().to_string()
        })
        .collect();
    let sides: Vec<_> = sides.iter().map(String::as_str).collect();
    commit_wiki(&clone, wiki.trim(), &sides);
    setup.refuses(&clone, "joins more than 16 others").await;

    // `git commit-tree` leaves out a parent that it has already.
    let parent = git(&clone, &["rev-parse", "origin/main"]);
    let parents = format!("parent {}\n", parent.trim()).repeat(5000);
    let who = "Owner <o@o> 1700000000 +0000";
    let text = format!(
        "tree {}\n{parents}author {who}\ncommitter {who}\n\nx\n",
        root.trim()
    );
    let file = clone.join(".git/commit");
    std::fs::write(&file, text).unwrap();
    let write = ["hash-object", "-t", "commit", "-w", file.to_str().unwrap()];
    let commit = git(&clone, &write);
    git(&clone, &["update-ref", "refs/heads/main", commit.trim()]);
    setup.refuses(&clone, "joins more than 16 others").await;

    commit_wiki(&clone, wiki.trim(), &sides[..16]);
    works(&setup.push(&clone).await);
    setup.is_whole();
}

/// A disk that does not take such a path would leave the push half made.
#[tokio::test]
async fn a_path_that_a_disk_may_not_take_is_refused() {
    let setup = Setup::new().await;
    let clone = setup.clone().await;
    let note = git(&clone, &["rev-parse", "HEAD:wiki/index.md"]);
    let file = |name: &str| tree(&clone, format!("100644 blob {}\t{name}\n", note.trim()));
    let long_name = file(&"n".repeat(256));
    let name = format!("{}.md", "n".repeat(95));
    let mut deep = file(&name);
    for _ in 0..4 {
        deep = tree(&clone, format!("040000 tree {deep}\t{}\n", "d".repeat(100)));
    }
    let longer = file(&"n".repeat(2000));
    for wiki in [long_name, longer] {
        commit_wiki(&clone, &wiki, &["origin/main"]);
        setup.refuses(&clone, "is too long").await;
    }
    commit_wiki(&clone, &deep, &["origin/main"]);
    let sentence = format!("/{name}. If it is on the hub already, rename it there.");
    setup.refuses(&clone, &sentence).await;
    let latin = std::ffi::OsStr::from_bytes(b"wiki/caf\xe9.md");
    git(&clone, &["reset", "--hard", "origin/main"]);
    std::fs::write(clone.join(latin), "mine\n").unwrap();
    commit_all(&clone);
    setup.refuses(&clone, "is not UTF-8").await;
    setup.is_whole();
}

/// Git takes a push that names what the hub has and the client never sent. On `main` it could then
/// be fetched.
#[tokio::test]
async fn a_push_cannot_bring_out_what_is_not_on_main() {
    let setup = Setup::new().await;
    let clone = setup.clone().await;
    setup.hide_a_branch_and_a_tag();
    git_run(&setup.space, &["checkout", "other"]).unwrap();
    let lines: String = (0..2000_u64)
        .map(|n| format!("{}\n", n * n * 7919))
        .collect();
    write(&setup.space, "wiki/hidden.md", &lines);
    setup.end_turn();
    let hidden = setup.commit().trim().to_string();
    git_run(&setup.space, &["checkout", "main"]).unwrap();
    let main = setup.commit().trim().to_string();
    // So that the commits can be made here. They are sent without what they name.
    let space = setup.space.to_string_lossy().to_string();
    git(&clone, &["fetch", &space, "other"]);
    let wiki = git(&clone, &["rev-parse", "origin/main:wiki"]);
    let hidden_wiki = git(&clone, &["rev-parse", &format!("{hidden}:wiki")]);
    let hidden_file = git(&clone, &["rev-parse", &format!("{hidden}:wiki/hidden.md")]);
    let names_the_file = tree(
        &clone,
        format!("100644 blob {}\tmine.md\n", hidden_file.trim()),
    );
    for (what, wiki, parents) in [
        ("a commit", wiki.trim(), vec!["origin/main", &hidden]),
        ("a folder", hidden_wiki.trim(), vec!["origin/main"]),
        ("a file", names_the_file.as_str(), vec!["origin/main"]),
    ] {
        commit_wiki(&clone, wiki, &parents);
        let commit = git(&clone, &["rev-parse", "HEAD"]);
        let root = git(&clone, &["rev-parse", "HEAD^{tree}"]);
        let pack = pack(&clone, format!("{commit}{root}{names_the_file}\n"));
        assert!(setup.refuses_pack(&commit, &pack).await, "{what}");
        assert_eq!(setup.commit().trim(), main, "{what}");
    }
    // A new file, sent only as a difference from the hidden one.
    let mine = git(&clone, &["show", &format!("{hidden}:wiki/hidden.md")]) + "mine\n";
    git(&clone, &["checkout", "-B", "main", "origin/main"]);
    write(&clone, "wiki/hidden.md", &mine);
    commit_all(&clone);
    let commit = git(&clone, &["rev-parse", "HEAD"]);
    let pack = format!(
        "printf '%s\\n' {} ^{hidden} | git pack-objects --stdout -q --revs --thin --shallow",
        commit.trim()
    );
    let pack = std::process::Command::new("sh")
        .args(["-c", &pack])
        .current_dir(&clone)
        .output()
        .unwrap();
    works(&pack);
    assert!(pack.stdout.len() < 2000, "it was sent whole");
    assert!(
        setup.refuses_pack(&commit, &pack.stdout).await,
        "a difference"
    );
    assert_eq!(setup.commit().trim(), main);
    // Who has it all can push it.
    commit_wiki(&clone, hidden_wiki.trim(), &["origin/main", &hidden]);
    works(&setup.push(&clone).await);
    assert_eq!(read(&setup.space, "wiki/hidden.md"), lines);
    setup.is_whole();
}

#[tokio::test]
async fn a_push_may_name_what_only_an_older_commit_of_main_has() {
    let setup = Setup::new().await;
    write(&setup.space, "wiki/index.md", "newer\n");
    setup.end_turn();
    let clone = setup.clone().await;
    let older = git(&clone, &["rev-parse", "origin/main~1:wiki"]);
    commit_wiki(&clone, older.trim(), &["origin/main"]);
    let commit = git(&clone, &["rev-parse", "HEAD"]);
    let root = git(&clone, &["rev-parse", "HEAD^{tree}"]);
    let pack = pack(&clone, format!("{commit}{root}"));
    assert!(!setup.refuses_pack(&commit, &pack).await);
    assert_eq!(setup.commit(), commit);
    setup.is_whole();
}

#[tokio::test]
async fn only_main_moves_and_only_forward() {
    let setup = Setup::new().await;
    write(&setup.space, "wiki/second.md", "second\n");
    setup.end_turn();
    let before = setup.commit();
    let clone = setup.clone().await;
    // The config of the space cannot allow more.
    for (key, value) in [
        ("receive.denyDeletes", "false"),
        ("receive.denyNonFastForwards", "false"),
        ("receive.denyCurrentBranch", "ignore"),
        ("receive.hideRefs", "!refs/heads/other"),
        ("receive.fsckObjects", "false"),
    ] {
        git_run(&setup.space, &["config", key, value]).unwrap();
    }
    git(&clone, &["reset", "--hard", "HEAD^"]);
    write(&clone, "wiki/mine.md", "mine\n");
    commit_all(&clone);
    git(&clone, &["tag", "mine"]);
    for (refspec, sentence) in [
        ("+main", "non-fast-forward"),
        ("+main~1:main", "non-fast-forward"),
        (":main", "deletion"),
        ("main:other", "hidden ref"),
        ("mine", "hidden ref"),
        ("main:refs/anything/x", "hidden ref"),
    ] {
        let said = fails(&setup.arm.git_in(&clone, &["push", "origin", refspec]).await);
        assert!(said.contains(sentence), "{refspec}: {said}");
    }
    // Written by hand, as `git` does not send them.
    let ids = [before.trim().to_string(), "0".repeat(40)];
    let old = git(&clone, &["rev-parse", "HEAD^"]);
    for (from, to, name) in [
        (&ids[0], old.trim(), "HEAD"),
        (&ids[1], old.trim(), "HEAD"),
        (&ids[1], ids[0].trim(), "refs/heads/../../config"),
        (&old.trim().to_string(), ids[0].trim(), "refs/heads/main"),
        (&ids[1], ids[0].trim(), "refs/heads/main"),
    ] {
        let line = format!("{from} {to} {name}\0report-status side-band-64k\n");
        let mut body = format!("{:04x}{line}0000", line.len() + 4).into_bytes();
        // A pack without objects.
        body.extend(b"PACK\0\0\0\x02\0\0\0\0\x02\x9d\x08\x82\x3b\xd8\xa8\xea\xb5\x10\xadj\xc7\\\x82<\xfd>\xd3\x1e");
        let request = Client::new()
            .post(format!("{}/git-receive-pack", setup.address()))
            .header(header::AUTHORIZATION, basic(&setup.token));
        let (status, _, said) = answer(request.body(body)).await;
        assert_eq!(status, StatusCode::OK, "{said}");
        assert!(said.contains("ng "), "{name}: {said}");
    }
    let refs = git_run(&setup.space, &["for-each-ref", "--format=%(refname)"]).unwrap();
    assert_eq!(refs, "refs/heads/main\n");
    assert_eq!(setup.commit(), before);
    setup.is_whole();
}

/// He pulled a change of agent.yaml from the hub, and his push carries it back in a merge.
#[tokio::test]
async fn a_merge_with_what_the_hub_changed_is_taken_and_one_without_it_is_not() {
    let setup = Setup::new().await;
    let clone = setup.clone().await;
    let yaml = "agents/polvo/agent.yaml";
    let changed = read(&setup.space, yaml) + "# changed on the hub\n";
    write(&setup.space, yaml, &changed);
    std::os::unix::fs::symlink("index.md", setup.space.join("wiki/link.md")).unwrap();
    checkpoint_space(&setup.space, "user", "Edit", None).unwrap();
    write(&clone, "wiki/mine.md", "mine\n");
    commit_all(&clone);
    git(&clone, &["branch", "mine"]);
    works(&setup.arm.git_in(&clone, &["fetch"]).await);

    git(&clone, &["merge", "-s", "ours", "origin/main"]);
    setup
        .refuses(&clone, "A push cannot change agents/polvo/agent.yaml")
        .await;
    git(&clone, &["reset", "--hard", "mine"]);
    git(&clone, &["merge", "origin/main"]);
    works(&setup.push(&clone).await);
    assert_eq!(read(&setup.space, yaml), changed);
    setup.is_whole();
}

#[tokio::test]
async fn a_shared_folder_stays_when_its_last_file_goes() {
    let setup = Setup::new().await;
    write(&setup.space, "tasks/only/only.md", "one\n");
    let clone = setup.clone().await;
    checkpoint_space(&setup.space, "ada", "Task", None).unwrap();
    works(&setup.arm.git_in(&clone, &["pull"]).await);
    // A sandbox has mounted this very folder.
    let folder = |name| std::fs::metadata(setup.space.join(name)).unwrap().ino();
    let before = [folder("tasks"), folder("wiki")];
    git(&clone, &["rm", "-r", "tasks", "wiki"]);
    git(&clone, &["commit", "-m", "Done"]);
    works(&setup.push(&clone).await);
    assert_eq!([folder("tasks"), folder("wiki")], before);
    for name in ["tasks", "wiki"] {
        let left = std::fs::read_dir(setup.space.join(name)).unwrap().count();
        assert_eq!(left, 0, "{name}");
    }
    setup.is_whole();
}

#[tokio::test]
async fn what_a_cut_off_push_left_in_git_is_never_content_and_goes_with_the_next_push() {
    let setup = Setup::new().await;
    let clone = setup.clone().await;
    write(&setup.space, ".git/polvo-push/old/files/wiki/a.md", "half");
    write(&setup.space, ".git/polvo-push/old/index.lock", "");
    write(&setup.space, "wiki/turn.md", "a turn\n");
    checkpoint_space(&setup.space, "ada", "Work", None).unwrap();
    let listed = git_run(&setup.space, &["ls-files"]).unwrap();
    assert!(!listed.contains("polvo-push"), "{listed}");

    works(&setup.arm.git_in(&clone, &["pull"]).await);
    // Also with one that brings nothing.
    works(&setup.push(&clone).await);
    setup.is_whole();
    write(&clone, "wiki/mine.md", "mine\n");
    commit_all(&clone);
    works(&setup.push(&clone).await);
    assert!(!setup.space.join("wiki/a.md").exists());
    setup.is_whole();
}

/// No commit of the hub takes such a file, so a pull does not bring it either.
#[tokio::test]
async fn an_ignored_file_that_a_cut_off_push_has_placed_stops_no_push() {
    let setup = Setup::new().await;
    write(&setup.space, "wiki/.gitignore", "*.log\n");
    setup.end_turn();
    let clone = setup.clone().await;
    write(&clone, "wiki/a.log", "mine\n");
    write(&clone, "wiki/b.md", "mine\n");
    git(&clone, &["add", "--force", "wiki/a.log"]);
    commit_all(&clone);
    write(&setup.space, "wiki/a.log", "an agent's\n");
    setup
        .refuses(&clone, "The hub has its own wiki/a.log")
        .await;
    write(&setup.space, "wiki/a.log", "mine\n");
    works(&setup.push(&clone).await);
    assert_eq!(read(&setup.space, "wiki/b.md"), "mine\n");
    setup.is_whole();
}

#[tokio::test]
async fn a_folder_can_take_the_place_of_a_link() {
    let setup = Setup::new().await;
    write(&setup.space, "wiki/real/f.md", "real\n");
    std::os::unix::fs::symlink("real", setup.space.join("wiki/link")).unwrap();
    setup.end_turn();
    let clone = setup.clone().await;
    std::fs::remove_file(clone.join("wiki/link")).unwrap();
    write(&clone, "wiki/link/new.md", "mine\n");
    commit_all(&clone);
    works(&setup.push(&clone).await);
    assert!(!setup.space.join("wiki/link").is_symlink());
    assert_eq!(read(&setup.space, "wiki/link/new.md"), "mine\n");
    assert!(!setup.space.join("wiki/real/new.md").exists());
    setup.is_whole();
}

#[tokio::test]
async fn a_push_that_stalls_or_is_cut_off_holds_nothing() {
    let setup = Setup::new().await;
    let line = format!("POST /git/{}/git-receive-pack", setup.space_id);
    for leaves in [true, false] {
        let mut push = setup.open(&line, "Content-Length: 5000\r\n").await;
        push.write_all(b"00a0half a request").await.unwrap();
        let pushes = setup.hub.data.path().join("pushes");
        let here = || std::fs::read_dir(&pushes).is_ok_and(|entries| entries.count() == 1);
        wait_until(Duration::from_secs(10), here).await;
        assert!(!setup.space.join(".git/index.lock").exists());
        // A turn ends, and another push is taken.
        write(&setup.space, "wiki/turn.md", &format!("{leaves}\n"));
        setup.end_turn();
        drop(lock_agent_files(&setup.space));
        let _ = std::fs::remove_dir_all(setup.arm.home.path().join("clone"));
        let clone = setup.clone().await;
        write(&clone, "wiki/mine.md", &format!("{leaves}\n"));
        commit_all(&clone);
        works(&setup.push(&clone).await);

        if leaves {
            drop(push);
        } else {
            pass(601).await;
            let mut said = vec![0; 12];
            push.read_exact(&mut said).await.unwrap();
            assert_eq!(said, b"HTTP/1.1 408");
        }
        wait_until(Duration::from_secs(10), || !here()).await;
        setup.is_whole();
    }
}

/// Also when his computer goes away meanwhile: the push is made whole, or not at all.
#[tokio::test]
async fn a_push_waits_while_the_files_of_an_agent_are_saved() {
    let setup = Setup::new().await;
    let clone = setup.clone().await;
    for leaves in [false, true] {
        write(&clone, "wiki/mine.md", &format!("{leaves}\n"));
        commit_all(&clone);
        let before = setup.commit();
        let pushed = git(&clone, &["rev-parse", "HEAD"]);
        let folder = setup.arm.home.path().join(format!("signs-{leaves}"));
        std::fs::create_dir(&folder).unwrap();
        let signs = folder.display();
        let wait = format!("touch '{signs}/asked'; until [ -e '{signs}/go' ]; do sleep 0.05; done");
        setup.during_the_push(&clone, &wait);
        let mut push = Box::pin(setup.push(&clone));
        let asked = folder.join("asked");
        tokio::select! {
            said = &mut push => panic!("{said:?}"),
            () = wait_until(Duration::from_secs(20), || asked.exists()) => {}
        }

        let (release, released) = std::sync::mpsc::channel::<()>();
        let (locked, is_locked) = std::sync::mpsc::channel();
        let space = setup.space.clone();
        let saving = std::thread::spawn(move || {
            let _guard = lock_agent_files(&space);
            locked.send(()).unwrap();
            let _ = released.recv();
        });
        is_locked.recv().unwrap();
        std::fs::write(folder.join("go"), "").unwrap();
        let waited = tokio::time::timeout(Duration::from_secs(2), &mut push).await;
        assert!(waited.is_err(), "the push did not wait: {waited:?}");
        assert_eq!(setup.commit(), before);
        if leaves {
            drop(push);
            tokio::time::sleep(Duration::from_millis(300)).await;
            drop(release);
        } else {
            drop(release);
            works(&push.await);
        }
        saving.join().unwrap();
        wait_until(Duration::from_secs(20), || setup.commit() == pushed).await;
        let pushes = setup.hub.data.path().join("pushes");
        let gone = || std::fs::read_dir(&pushes).unwrap().count() == 0;
        wait_until(Duration::from_secs(20), gone).await;
        assert_eq!(read(&setup.space, "wiki/mine.md"), format!("{leaves}\n"));
        setup.is_whole();
    }
}

#[tokio::test]
async fn an_arm_that_is_removed_during_its_push_changes_nothing() {
    let setup = Setup::new().await;
    let clone = setup.clone().await;
    write(&clone, "wiki/mine.md", "mine\n");
    commit_all(&clone);
    let before = setup.commit();
    let line = format!("POST /git/{}/git-receive-pack", setup.space_id);
    let mut push = setup.open(&line, "Content-Length: 4\r\n").await;
    push.write_all(b"00").await.unwrap();
    pass(1).await;
    let id = setup.hub.arms().await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    setup
        .hub
        .owner(Method::DELETE, &format!("/arms/{id}"))
        .await;
    push.write_all(b"00").await.unwrap();
    let mut said = vec![0; 12];
    push.read_exact(&mut said).await.unwrap();
    assert_eq!(said, b"HTTP/1.1 401");
    fails(&setup.push(&clone).await);
    assert_eq!(setup.commit(), before);
}

#[tokio::test]
async fn a_push_that_is_too_large_is_refused() {
    let setup = Setup::new().await;
    let line = format!("POST /git/{}/git-receive-pack", setup.space_id);
    let mut push = setup.open(&line, "Content-Length: 200000000\r\n").await;
    let piece = vec![b'0'; 1024 * 1024];
    for _ in 0..101 {
        if push.write_all(&piece).await.is_err() {
            break;
        }
    }
    let mut said = vec![0; 12];
    push.read_exact(&mut said).await.unwrap();
    assert_eq!(said, b"HTTP/1.1 413");
    drop(push);
    setup.keeps_no_push();

    // Small on the way, and large on the disk.
    let clone = setup.clone().await;
    let large = std::fs::File::create(clone.join("wiki/large.bin")).unwrap();
    large.set_len(501 * 1024 * 1024).unwrap();
    commit_all(&clone);
    setup.refuses(&clone, "larger than 500 MB together").await;
}
