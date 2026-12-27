//! A stop of the hub in the middle of a `git push`: each file of the space is then as it was or as
//! pushed, and after the next start `git pull --rebase && git push` brings the rest. And an agent
//! that writes in the middle of one: its text stays.
#![cfg(target_os = "linux")]

mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use polvo::spaces::git::{checkpoint_space, git_run};
use rand::Rng;
use reqwest::Client;
use rustix::process::{Pid, Signal, kill_process, kill_process_group};
use serde_json::{Value, json};
use support::space_git::{Computer, add_space, fails, works, write_program};
use support::wait_until;
use tempfile::TempDir;

/// How often the hub is stopped. More rounds find more, such as 60 for a change to how a push is
/// taken.
const ROUNDS: &str = "POLVO_TEST_STOPS";
const SOON: Duration = Duration::from_secs(30);
const FILES: usize = 400;

/// The program itself, which leads a process group with every Git that it starts.
struct Hub {
    process: Child,
}

impl Hub {
    async fn start(data: &Path, port: u16) -> Self {
        Self::start_with(Path::new(""), data, port).await
    }

    /// Takes programs from the folder `programs` first.
    async fn start_with(programs: &Path, data: &Path, port: u16) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_polvo"));
        let path = std::env::var("PATH").unwrap();
        if programs.is_dir() {
            command.env("PATH", format!("{}:{path}", programs.display()));
        }
        command
            .args(["serve", "--no-open", "--runtime", "scripted"])
            .args(["--port", &port.to_string(), "--data-dir"])
            .arg(data)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        let hub = Self {
            process: command.spawn().unwrap(),
        };
        let answers = || std::net::TcpStream::connect(("127.0.0.1", port)).is_ok();
        wait_until(SOON, answers).await;
        hub
    }

    /// Sends the signal to the hub, or as systemd does also to every Git of it, and waits until all
    /// have ended.
    fn stop(mut self, signal: Signal, with_git: bool) {
        let id = Pid::from_child(&self.process);
        match with_git {
            true => kill_process_group(id, signal).unwrap(),
            false => kill_process(id, signal).unwrap(),
        }
        self.process.wait().unwrap();
        let start = Instant::now();
        while is_running(id) {
            assert!(start.elapsed() < SOON, "a Git of the hub does not end");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Hub {
    fn drop(&mut self) {
        let _ = kill_process_group(Pid::from_child(&self.process), Signal::KILL);
        let _ = self.process.wait();
    }
}

/// Whether a process of the group runs. One that has ended can stay as a zombie.
fn is_running(group: Pid) -> bool {
    let group = group.as_raw_nonzero().to_string();
    let processes = std::fs::read_dir("/proc").unwrap().flatten();
    let mut stats = processes.filter_map(|p| std::fs::read_to_string(p.path().join("stat")).ok());
    stats.any(|stat| {
        // `<id> (<name>) <state> <parent> <group> …`
        let about = stat.rsplit(')').next().unwrap_or_default();
        let about: Vec<_> = about.split_whitespace().collect();
        about.first() != Some(&"Z") && about.get(2) == Some(&group.as_str())
    })
}

/// Each file with what Git keeps of it: its kind, whether it can run, and its content.
type Files = BTreeMap<PathBuf, (bool, bool, Vec<u8>)>;

fn files(root: &Path) -> Files {
    let mut files = Files::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let about = path.symlink_metadata().unwrap();
            if about.is_dir() {
                if path != root.join(".git") {
                    folders.push(path);
                }
                continue;
            }
            let content = match about.is_symlink() {
                true => std::fs::read_link(&path)
                    .unwrap()
                    .as_os_str()
                    .as_bytes()
                    .to_vec(),
                false => std::fs::read(&path).unwrap(),
            };
            let runs = about.mode() & 0o100 != 0;
            let name = path.strip_prefix(root).unwrap().to_path_buf();
            files.insert(name, (about.is_symlink(), runs, content));
        }
    }
    files
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

const ODD: [&str; 6] = [
    "-rf \"it's\".md",
    ":(top)[a]*.md",
    "back\\slash\ttab.md",
    "line\nbreak.md",
    "語 é.md",
    " .md ",
];

fn text(name: &str) -> String {
    format!("# {name}\n").repeat(400)
}

fn fill(space: &Path) {
    for file in 0..FILES {
        write(
            space,
            &format!("wiki/old/{file}.md"),
            &text(&format!("old {file}")),
        );
        write(space, &format!("wiki/same/{file}.md"), "same\n");
        write(space, &format!("wiki/changed/{file}.md"), "old\n");
    }
    for name in ODD {
        write(space, &format!("wiki/odd/{name}"), "old\n");
        write(space, &format!("wiki/odd-gone/{name}"), "old\n");
    }
    write(space, "skills/starter/run.sh", "echo\n");
    write(space, "wiki/.gitignore", "*.log\n");
    symlink("index.md", space.join("wiki/link-gone")).unwrap();
    symlink("index.md", space.join("wiki/link-to-file")).unwrap();
}

/// A folder with a new name, changed files, one that can run now, links that go, odd names, and a
/// file that a `.gitignore` names.
fn change(clone: &Path) {
    std::fs::rename(clone.join("wiki/old"), clone.join("wiki/new")).unwrap();
    for file in 0..FILES {
        write(
            clone,
            &format!("wiki/changed/{file}.md"),
            &text(&format!("changed {file}")),
        );
    }
    for name in ODD {
        write(clone, &format!("wiki/odd/{name}"), &text("odd"));
        write(clone, &format!("wiki/odd-new/{name}"), &text("odd"));
    }
    std::fs::remove_dir_all(clone.join("wiki/odd-gone")).unwrap();
    let script = clone.join("skills/starter/run.sh");
    std::fs::set_permissions(script, std::fs::Permissions::from_mode(0o755)).unwrap();
    for link in ["wiki/link-gone", "wiki/link-to-file"] {
        std::fs::remove_file(clone.join(link)).unwrap();
    }
    write(clone, "wiki/link-to-file", "a file\n");
    write(clone, "wiki/a.log", "a log\n");
    git_run(clone, &["add", "--force", "wiki/a.log"]).unwrap();
}

fn free_port() -> u16 {
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    free.local_addr().unwrap().port()
}

async fn token(url: &str, key: &str) -> String {
    let post = |path: &str| Client::new().post(format!("{url}/api/v1{path}"));
    let code = post("/arms/codes").bearer_auth(key).send().await.unwrap();
    let code: Value = code.json().await.unwrap();
    let join = post("/arms/join").json(&json!({ "code": code["code"], "name": "Studio" }));
    let joined: Value = join.send().await.unwrap().json().await.unwrap();
    joined["token"].as_str().unwrap().to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hub_that_is_stopped_during_a_push_leaves_whole_files_and_goes_on() {
    let rounds = std::env::var(ROUNDS).map_or(6, |rounds| rounds.parse().unwrap());
    let folder = TempDir::new().unwrap();
    let (data, space) = (folder.path().join("data"), folder.path().join("space"));
    let port = free_port();
    let url = format!("http://127.0.0.1:{port}");

    let mut hub = Hub::start(&data, port).await;
    let key = std::fs::read_to_string(data.join("install.key")).unwrap();
    let space_id = add_space(&url, key.trim(), &space).await;
    let arm = Computer::new(&token(&url, key.trim()).await);
    fill(&space);
    let who = ["-c", "user.name=a", "-c", "user.email=a@a"];
    let commit = |root: &Path| {
        git_run(root, &["add", "--all"]).unwrap();
        git_run(root, &[&who[..], &["commit", "-qm", "x"]].concat()).unwrap();
        git_run(root, &["rev-parse", "HEAD"])
            .unwrap()
            .trim()
            .to_string()
    };
    let base = commit(&space);
    works(
        &arm.git(&["clone", &format!("{url}/git/{space_id}"), "clone"])
            .await,
    );
    let clone = arm.home.path().join("clone");
    change(&clone);
    commit(&clone);
    let (before, after) = (files(&space), files(&clone));
    let paths: BTreeSet<_> = before.keys().chain(after.keys()).cloned().collect();

    // Each round gets this one: `git pull --rebase` drops a commit that it once saw on the hub.
    let not_pushed = folder.path().join("clone");
    let copy = |from: &Path, to: &Path| {
        let copy = Command::new("cp").arg("-a").args([from, to]).output();
        works(&copy.unwrap());
    };
    copy(&clone, &not_pushed);
    let started = Instant::now();
    works(&arm.git_in(&clone, &["push"]).await);
    let whole_push = started.elapsed();
    assert_eq!(files(&space), after);

    let (mut as_before, mut as_pushed, mut mixed, mut locks) = (0, 0, 0, 0);
    for round in 0..rounds {
        git_run(&space, &["reset", "--quiet", "--hard", &base]).unwrap();
        git_run(&space, &["clean", "-ffdxq"]).unwrap();
        std::fs::remove_dir_all(&clone).unwrap();
        copy(&not_pushed, &clone);
        let signal = [Signal::TERM, Signal::KILL][round % 2];
        let with_git = round % 4 < 2;
        // Every other pair of rounds stops at any moment, and the rest once the first file is there.
        let at_the_files = round % 8 < 4;
        let push = arm.git_in(&clone, &["push"]);
        let first = space.join("wiki/changed/0.md");
        let stop = tokio::task::spawn_blocking(move || {
            let started = Instant::now();
            let mut wait = whole_push.mul_f64(rand::rng().random_range(0.0..1.0));
            if at_the_files {
                while started.elapsed() < SOON
                    && std::fs::metadata(&first).is_ok_and(|f| f.len() < 5)
                {
                    std::hint::spin_loop();
                }
                wait = started.elapsed() + whole_push.mul_f64(rand::rng().random_range(0.0..0.2));
            }
            while started.elapsed() < wait {
                std::hint::spin_loop();
            }
            hub.stop(signal, with_git);
        });
        let (_, stopped) = tokio::join!(push, stop);
        stopped.unwrap();

        let left = files(&space);
        let about = format!("round {round}, {signal:?}, with Git: {with_git}");
        for path in paths.iter().chain(left.keys()) {
            let found = left.get(path);
            assert!(
                found == before.get(path) || found == after.get(path),
                "{about}: {path:?} is neither as before nor as pushed"
            );
        }
        match (left == before, left == after) {
            (true, _) => as_before += 1,
            (_, true) => as_pushed += 1,
            _ => mixed += 1,
        }
        // Only a Git that is killed in the moment in which it moves `main` leaves a lock.
        for lock in ["index.lock", "HEAD.lock", "refs/heads/main.lock"] {
            let path = space.join(".git").join(lock);
            if path.exists() {
                assert!(signal == Signal::KILL && with_git, "{about}: {lock}");
                assert!(lock != "index.lock", "{about}");
                locks += 1;
                std::fs::remove_file(path).unwrap();
            }
        }

        hub = Hub::start(&data, port).await;
        // The first push has the hub commit what is there, and is then told to pull.
        let mut tries = 0;
        loop {
            let push = arm.git_in(&clone, &["push"]).await;
            if push.status.success() {
                break;
            }
            tries += 1;
            assert!(tries < 3, "{about}: the push is not taken");
            let said = fails(&push);
            assert!(said.contains("fetch first"), "{about}: {said}");
            works(&arm.git_in(&clone, &["pull", "--rebase"]).await);
        }
        let ended = files(&space);
        let differs = |path: &&PathBuf| ended.get(*path) != after.get(*path);
        let other: Vec<_> = paths.iter().filter(differs).collect();
        assert!(
            ended == after,
            "{about}: these are not as pushed: {other:?}"
        );
        assert_eq!(
            git_run(&space, &["status", "--porcelain"]).unwrap(),
            "",
            "{about}"
        );
        let staging = space.join(".git/polvo-push");
        let staged = std::fs::read_dir(staging).map_or(0, |entries| entries.count());
        assert_eq!(staged, 0, "{about}");
    }
    git_run(&space, &["fsck", "--strict"]).unwrap();
    println!(
        "{rounds} stops: {as_before} as before, {as_pushed} as pushed, {mixed} mixed, 0 between, {locks} locks"
    );
}

/// The hub's Git runs the script `now`, once, at the end of the last `git status` before a push
/// changes the files.
#[tokio::test(flavor = "multi_thread")]
async fn what_an_agent_writes_after_the_last_check_of_a_push_stays() {
    let folder = TempDir::new().unwrap();
    let [data, space, programs] = ["data", "space", "programs"].map(|f| folder.path().join(f));
    let now = folder.path().join("now");
    std::fs::create_dir(&programs).unwrap();
    let git = Command::new("sh").args(["-c", "command -v git"]).output();
    let git = works(&git.unwrap());
    let (git, script) = (git.trim(), now.display());
    let wrapper = format!(
        r#"'{git}' "$@"; code=$?
case " $* " in *" --ignored "*) [ -e '{script}' ] && . '{script}' && rm '{script}';; esac
exit $code"#
    );
    write_program(&programs.join("git"), &wrapper);
    let port = free_port();
    let url = format!("http://127.0.0.1:{port}");
    let _hub = Hub::start_with(&programs, &data, port).await;
    let key = std::fs::read_to_string(data.join("install.key")).unwrap();
    let space_id = add_space(&url, key.trim(), &space).await;
    let arm = Computer::new(&token(&url, key.trim()).await);
    for file in ["changed", "gone"] {
        write(&space, &format!("wiki/{file}.md"), "old\n");
    }
    let end_turn = || checkpoint_space(&space, "ada", "Work", None).unwrap();
    end_turn();
    let address = format!("{url}/git/{space_id}");
    works(&arm.git(&["clone", &address, "clone"]).await);
    let clone = arm.home.path().join("clone");

    for file in ["changed", "gone", "new"] {
        works(&arm.git_in(&clone, &["fetch"]).await);
        works(
            &arm.git_in(&clone, &["reset", "--hard", "origin/main"])
                .await,
        );
        let path = format!("wiki/{file}.md");
        // As long as the old text, and written in the same moment.
        let written = space.join(&path);
        let agent = format!("printf 'her\\n' > '{}'", written.display());
        std::fs::write(&now, agent).unwrap();
        if file == "gone" {
            std::fs::remove_file(clone.join(&path)).unwrap();
        } else {
            write(&clone, &path, "his\n");
        }
        let before = files(&space);
        let said = fails(&push_of(&arm, &clone, "wiki/other.md").await);
        assert!(!now.exists());
        assert!(
            said.contains(&format!("{path} was changed on the hub")),
            "{said}"
        );
        assert_eq!(std::fs::read_to_string(&written).unwrap(), "her\n");
        let mut after = files(&space);
        let name = PathBuf::from(&path);
        after.remove(&name);
        let others: Files = before.into_iter().filter(|(p, _)| *p != name).collect();
        assert!(after == others, "{path}: another file changed");
        end_turn();
    }
}

/// Writes one more file, and pushes all that is changed.
async fn push_of(arm: &Computer, clone: &Path, more: &str) -> std::process::Output {
    write(clone, more, "more\n");
    works(&arm.git_in(clone, &["add", "--all"]).await);
    works(&arm.git_in(clone, &["commit", "-m", "Mine"]).await);
    arm.git_in(clone, &["push"]).await
}
