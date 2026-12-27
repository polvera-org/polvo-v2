//! A task that the owner moved with `git push` is his change, as one that he moves in the app.

mod support;

use std::cell::Cell;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use anyhow::Result;
use async_trait::async_trait;
use polvo::extensions::write_built_in;
use polvo::runtime::{Runtime, RuntimeEvent, TurnRequest};
use polvo::spaces::git::{checkpoint_space, git_run};
use polvo::spaces::lock::lock_agent_files;
use polvo::spaces::push::take_push;
use polvo::spaces::task_changes::{note_task_changes, note_tasks_of_space};
use polvo::storage::DoneTask;
use polvo::types::{RunId, RunOutcome};
use polvo::workflows::dispatch_events;
use reqwest::{Client, Method, StatusCode};
use rusqlite::Connection;
use sandcrab_workflow::RunFilter;
use serde_json::{Value, json};
use support::hub::Hub;
use support::space_git::{Setup, fails, works, write_program};
use support::wait_until;
use tokio::sync::Notify;
use tokio::sync::mpsc::Sender;

const SOON: Duration = Duration::from_secs(60);

/// An agent that, asked to `move c`, moves the task `c` to doing with a tool call that names it,
/// and works on until the test lets it end. Any other turn ends at once.
#[derive(Default)]
struct Worker {
    go_on: Notify,
}

#[async_trait]
impl Runtime for Worker {
    async fn run_turn(&self, req: TurnRequest, sink: Sender<RuntimeEvent>) {
        sink.send(RuntimeEvent::RunStarted).await.unwrap();
        if req.text == "move c" {
            let started = RuntimeEvent::ToolStarted {
                tool_call_id: "call".to_string(),
                name: "bash".to_string(),
                input: json!({ "command": "sed -i s/todo/doing/ tasks/c/c.md" }),
            };
            sink.send(started).await.unwrap();
            self.go_on.notified().await;
        }
        let finished = RuntimeEvent::RunFinished {
            outcome: RunOutcome::Succeeded,
            error: None,
        };
        let _ = sink.send(finished).await;
    }

    async fn cancel(&self, _run_id: &RunId) {}
}

fn write_task(space: &Path, id: &str, status: &str) {
    let text = format!("---\nstatus: {status}\n---\n# Task {id}\n");
    write(space, &format!("tasks/{id}/{id}.md"), text);
}

fn write(space: &Path, path: &str, text: impl AsRef<[u8]>) {
    let path = space.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A hub whose space has the tasks `a`, `b` and `c` to do, which Polvo has looked at, and a workflow
/// that is on for a task that is done. The arm has a clone of it.
struct Pushed {
    setup: Setup,
    clone: PathBuf,
    worker: Arc<Worker>,
}

impl Pushed {
    async fn new() -> Self {
        let worker = Arc::new(Worker::default());
        let setup = Setup::on(Hub::start_with(worker.clone(), None).await).await;
        write_built_in(setup.hub.data.path()).unwrap();
        for id in ["a", "b", "c"] {
            write_task(&setup.space, id, "todo");
        }
        let workflow = "steps: [{ id: answer, type: agent_turn, with: { chat: origin } }]";
        write(&setup.space, "workflows/answer.yaml", workflow);
        let _ = note_tasks_of_space(&setup.hub.storage, &setup.space_id.as_str().into());
        let uri = format!(
            "/spaces/{}/extensions/polvo/events/polvo.task-done/workflows/answer",
            setup.space_id
        );
        let read = format!("{uri}?agent_id=polvo");
        let (_, read) = setup.hub.owner(Method::GET, &read).await;
        let body = json!({ "agent_id": "polvo", "sha256": read["sha256"] });
        let put = setup.hub.owner_sends(Method::PUT, &uri, Some(body)).await;
        assert_eq!(put.0, StatusCode::OK, "{}", put.1);
        tokio::spawn(dispatch_events(setup.hub.turns.clone()));
        git_run(&setup.space, &["add", "--all"]).unwrap();
        let who = ["-c", "user.name=a", "-c", "user.email=a@a"];
        let commit = ["commit", "--quiet", "--message", "Start"];
        git_run(&setup.space, &[&who[..], &commit].concat()).unwrap();
        let clone = setup.clone().await;
        let pushed = Self {
            setup,
            clone,
            worker,
        };
        let first = "SELECT CAST(id AS TEXT) FROM task_changes ORDER BY id";
        assert_eq!(pushed.texts(first), ["1", "2", "3"]);
        pushed
    }

    fn database(&self) -> Connection {
        Connection::open(self.setup.hub.data.path().join("polvo.sqlite3")).unwrap()
    }

    fn texts(&self, sql: &str) -> Vec<String> {
        let database = self.database();
        let mut texts = database.prepare(sql).unwrap();
        let texts = texts.query_map([], |row| row.get(0)).unwrap();
        texts.collect::<rusqlite::Result<_>>().unwrap()
    }

    /// The rows since the start, sorted: the task, its status and who changed it.
    fn changes(&self) -> Vec<String> {
        self.texts(
            "SELECT task_id || ' ' || status || ' ' || actor FROM task_changes
             WHERE id > 3 ORDER BY 1",
        )
    }

    /// Waits until the events of `tasks`, one for each, have run their workflow.
    async fn started(&self, tasks: &[&str]) {
        let count = tasks.len();
        let done = "SELECT id FROM received_events WHERE state = 'done'";
        let count_rows = |sql: &str| {
            let sql = format!("SELECT COUNT(*) FROM ({sql})");
            let count = self
                .database()
                .query_row(&sql, [], |row| row.get::<_, usize>(0));
            count.unwrap()
        };
        wait_until(SOON, || count_rows(done) >= count).await;
        assert_eq!(count_rows("SELECT id FROM received_events"), count);
        let engine = self.setup.hub.turns.workflows().unwrap();
        let runs = engine.runs(&RunFilter::default()).unwrap();
        let task = |data: &Value| format!("{} {}", data["task"], data["actor"]).replace('"', "");
        let mut names: Vec<_> = runs.iter().map(|run| task(&run.input["data"])).collect();
        names.sort();
        assert_eq!(names, tasks);
    }

    async fn git(&self, args: &[&str]) -> std::process::Output {
        self.setup.arm.git_in(&self.clone, args).await
    }

    async fn commit(&self) {
        works(&self.git(&["add", "--all"]).await);
        works(&self.git(&["commit", "-m", "Mine"]).await);
    }

    async fn push(&self) -> std::process::Output {
        self.git(&["push", "origin", "main"]).await
    }

    /// Makes the push of the clone's last commit without the server, so that a test can act at a
    /// certain moment: `noted` runs after each look at the tasks, `raise` gets the ones done. The
    /// first look comes right before Git takes the push. Returns Git's answer.
    fn try_to_take(&self, noted: impl Fn(), raise: impl Fn(&[DoneTask])) -> Result<String> {
        let space = &self.setup.space;
        let old = git_run(space, &["rev-parse", "HEAD"]).unwrap();
        let new = git_run(&self.clone, &["rev-parse", "HEAD"]).unwrap();
        let (old, new) = (old.trim(), new.trim());
        let pack = format!("printf '{new}\\n^{old}\\n' | git pack-objects --revs --stdout -q");
        let pack = Command::new("sh")
            .args(["-c", &pack])
            .current_dir(&self.clone)
            .output()
            .unwrap();
        assert!(pack.status.success(), "{pack:?}");
        let line = format!("{old} {new} refs/heads/main\0report-status side-band-64k");
        let line = format!("{:04x}{line}0000", line.len() + 4);
        let folder = tempfile::tempdir().unwrap();
        let (request, trial) = (folder.path().join("push"), folder.path().join("trial"));
        std::fs::write(&request, [line.as_bytes(), &pack.stdout].concat()).unwrap();
        std::fs::create_dir(&trial).unwrap();
        let space_id = self.setup.space_id.as_str().into();
        let note = |by_owner: &_| {
            let storage = &self.setup.hub.storage;
            let done = note_task_changes(storage, &space_id, space, by_owner);
            noted();
            done
        };
        let answer = take_push(space, &request, &trial, note, raise)?;
        Ok(String::from_utf8_lossy(&answer).into_owned())
    }

    fn take(&self, noted: impl Fn(), raise: impl Fn(&[DoneTask])) {
        self.try_to_take(noted, raise).unwrap();
        let pushed = git_run(&self.clone, &["rev-parse", "HEAD"]).unwrap();
        assert_eq!(self.setup.commit(), pushed);
    }

    /// Makes a push that Git refuses for what `agent` writes in that moment. What the agent wrote is
    /// all that has changed in the space then. Returns Git's answer.
    fn is_refused_for(&self, agent: impl Fn()) -> String {
        let before = self.setup.commit();
        let answer = self.try_to_take(&agent, |_| {}).unwrap();
        assert!(answer.contains("ng refs/heads/main"), "{answer}");
        assert_eq!(self.setup.commit(), before);
        let status = ["status", "--porcelain", "--untracked-files=all"];
        let changed = git_run(&self.setup.space, &status).unwrap();
        assert_eq!(changed.lines().count(), 1, "{changed}");
        self.look();
        answer
    }

    /// What Polvo does before and after each turn.
    fn look(&self) {
        let space_id = self.setup.space_id.as_str().into();
        let _ = note_tasks_of_space(&self.setup.hub.storage, &space_id);
    }

    async fn owner_gets(&self, path: &str) -> Value {
        let path = format!("/spaces/{}/{path}", self.setup.space_id);
        let (status, answer) = self.setup.hub.owner(Method::GET, &path).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer
    }
}

#[tokio::test]
async fn a_push_is_the_owners_change_and_what_a_turn_moved_before_it_is_the_agents() {
    let pushed = Pushed::new().await;
    let hub = &pushed.setup.hub;
    let space_id = pushed.setup.space_id.as_str().into();
    let chat = hub
        .storage
        .create_thread(&space_id, &"polvo".into(), "Chat")
        .unwrap()
        .id;
    let id = uuid::Uuid::new_v4().to_string().into();
    let queued = hub
        .storage
        .enqueue_send(&space_id, "owner", &id, &chat, "move c", "hash")
        .unwrap();
    hub.turns.start(&space_id, &chat, "move c".into(), queued);
    let tools = "SELECT run_id FROM events WHERE kind = 'tool.started'";
    wait_until(SOON, || !pushed.texts(tools).is_empty()).await;
    // Its call has not ended, so nobody has looked at the tasks since.
    write_task(&pushed.setup.space, "c", "doing");

    write_task(&pushed.clone, "a", "done");
    write_task(&pushed.clone, "b", "doing");
    pushed.commit().await;
    // The hub commits what the agent moved, and then this push does not continue from it.
    fails(&pushed.push().await);
    assert!(pushed.changes().is_empty());
    works(&pushed.git(&["pull", "--rebase"]).await);
    // The owner works on that task too, and does not move it.
    write(&pushed.clone, "tasks/c/notes.md", "Mine\n");
    pushed.commit().await;
    works(&pushed.push().await);

    let rows = ["a done owner", "b doing owner", "c doing polvo"];
    assert_eq!(pushed.changes(), rows);
    pushed.started(&["a owner"]).await;
    let chats = pushed.owner_gets("tasks").await;
    let tasks = chats["tasks"].as_array().unwrap();
    let c = tasks.iter().find(|task| task["id"] == "c").unwrap();
    assert_eq!(c["chats"][0]["title"], "Chat");

    // The end of the turn finds nothing new.
    pushed.worker.go_on.notify_one();
    let ended = "SELECT id FROM runs WHERE finished_at IS NOT NULL AND status = 'succeeded'";
    wait_until(SOON, || pushed.texts(ended).len() == 2).await;
    assert_eq!(pushed.changes(), rows);
    pushed.started(&["a owner"]).await;
}

#[tokio::test]
async fn a_task_that_an_agent_made_during_the_push_is_the_agents() {
    let pushed = Pushed::new().await;
    write_task(&pushed.clone, "a", "doing");
    pushed.commit().await;
    // Runs after the first request, and so after the hub's commit.
    let made = format!(
        "mkdir '{0}/tasks/new' && echo '# New' > '{0}/tasks/new/new.md'",
        pushed.setup.space.display()
    );
    write_program(&pushed.clone.join(".git/hooks/pre-push"), &made);
    works(&pushed.push().await);
    assert_eq!(pushed.changes(), ["a doing owner", "new todo agent"]);
}

#[tokio::test]
async fn a_push_moves_no_task_with_another_file_in_its_folder() {
    let pushed = Pushed::new().await;
    let comment = "{\"by\":\"owner\",\"text\":\"Mine\"}\n";
    write(&pushed.clone, "tasks/x/comments.jsonl", comment);
    write(&pushed.clone, "tasks/y/files/y.md", "Mine\n");
    write(&pushed.clone, "tasks/z/x.md", "Mine\n");
    write_task(&pushed.clone, "a", "doing");
    pushed.commit().await;
    // An agent makes these tasks after the look before the push, while Git writes the files.
    let agent_moves = || {
        for id in ["x", "y", "z"] {
            write_task(&pushed.setup.space, id, "doing");
        }
    };
    pushed.take(agent_moves, |_| {});
    let rows = [
        "a doing owner",
        "x doing agent",
        "y doing agent",
        "z doing agent",
    ];
    assert_eq!(pushed.changes(), rows);
}

#[tokio::test]
async fn nobody_waits_for_the_events_of_a_push() {
    let pushed = Pushed::new().await;
    write_task(&pushed.clone, "a", "done");
    pushed.commit().await;
    let raised = Cell::new(0);
    let raise = |done: &[DoneTask]| {
        if done.is_empty() {
            return;
        }
        raised.set(raised.get() + done.len());
        // The rows are there first, so no other look finds the same change.
        assert_eq!(pushed.changes(), ["a done owner"]);
        let (sender, commits) = mpsc::channel();
        let space = pushed.setup.space.clone();
        std::thread::spawn(move || {
            let _files = lock_agent_files(&space);
            checkpoint_space(&space, "ada", "Work", None).unwrap();
            let _ = sender.send(());
        });
        let other = commits.recv_timeout(Duration::from_secs(10));
        other.expect("another writer goes on");
    };
    pushed.take(|| {}, raise);
    assert_eq!(raised.get(), 1);
}

#[tokio::test]
async fn a_push_that_goes_back_and_forth_starts_a_workflow_once() {
    let pushed = Pushed::new().await;
    for status in ["done", "todo", "done", "doing", "done"] {
        write_task(&pushed.clone, "a", status);
        pushed.commit().await;
    }
    // This one ends where it began.
    for status in ["done", "todo"] {
        write_task(&pushed.clone, "b", status);
        pushed.commit().await;
    }
    works(&pushed.push().await);
    assert_eq!(pushed.changes(), ["a done owner"]);
    pushed.started(&["a owner"]).await;

    // Work on a task that is done does not move it, nor does a push with nothing new.
    write(&pushed.clone, "tasks/a/notes.md", "More\n");
    pushed.commit().await;
    works(&pushed.push().await);
    works(&pushed.push().await);
    assert_eq!(pushed.changes(), ["a done owner"]);

    // Gone and back as done is old work.
    std::fs::remove_dir_all(pushed.clone.join("tasks/a")).unwrap();
    pushed.commit().await;
    works(&pushed.push().await);
    write_task(&pushed.clone, "a", "done");
    pushed.commit().await;
    works(&pushed.push().await);
    let rows = ["a deleted owner", "a done owner", "a done owner"];
    assert_eq!(pushed.changes(), rows);
    pushed.started(&["a owner"]).await;
}

#[tokio::test]
async fn a_refused_push_changes_no_record() {
    let pushed = Pushed::new().await;
    write_task(&pushed.clone, "a", "done");
    pushed.commit().await;
    let mine = works(&pushed.git(&["rev-parse", "HEAD"]).await);

    let settings = pushed.clone.join("space.yaml");
    let text = std::fs::read_to_string(&settings).unwrap();
    std::fs::write(&settings, format!("{text}# more\n")).unwrap();
    pushed.commit().await;
    fails(&pushed.push().await);
    assert!(pushed.changes().is_empty());

    // Refused for what an agent does during the push, the last check before Git writes the files.
    works(&pushed.git(&["reset", "--hard", mine.trim()]).await);
    let moved = format!(
        "sed -i s/todo/doing/ '{}/tasks/b/b.md'",
        pushed.setup.space.display()
    );
    write_program(&pushed.clone.join(".git/hooks/pre-push"), &moved);
    let said = fails(&pushed.push().await);
    assert!(said.contains("tasks/b/b.md was changed"), "{said}");
    assert!(pushed.changes().is_empty());
    pushed.started(&[]).await;
}

/// Git writes the files first and moves `main` last.
#[tokio::test]
async fn a_push_that_git_fails_at_the_end_leaves_no_file_and_no_record() {
    let pushed = Pushed::new().await;
    let space = &pushed.setup.space;
    write_task(&pushed.clone, "a", "done");
    write_task(&pushed.clone, "new", "done");
    std::fs::remove_dir_all(pushed.clone.join("tasks/b")).unwrap();
    pushed.commit().await;
    // What a Git that was stopped leaves.
    let lock = space.join(".git/refs/heads/main.lock");
    let make = format!("touch '{}'", lock.display());
    let hook = pushed.clone.join(".git/hooks/pre-push");
    write_program(&hook, &make);
    let before = pushed.setup.commit();
    let said = fails(&pushed.push().await);
    assert!(said.contains("main.lock"), "{said}");
    assert_eq!(pushed.setup.commit(), before);
    assert_eq!(git_run(space, &["status", "--porcelain"]).unwrap(), "");
    let task = std::fs::read_to_string(space.join("tasks/a/a.md")).unwrap();
    assert!(task.contains("status: todo"), "{task}");
    assert!(space.join("tasks/b/b.md").exists());
    assert!(!space.join("tasks/new").exists());
    let _ = note_tasks_of_space(
        &pushed.setup.hub.storage,
        &pushed.setup.space_id.as_str().into(),
    );
    assert!(pushed.changes().is_empty());

    std::fs::remove_file(&lock).unwrap();
    std::fs::remove_file(&hook).unwrap();
    works(&pushed.push().await);
    let rows = ["a done owner", "b deleted owner", "new done owner"];
    assert_eq!(pushed.changes(), rows);
    pushed.started(&["a owner", "new owner"]).await;
}

#[tokio::test]
async fn a_push_that_git_refuses_leaves_the_note_an_agent_adds_to_its_memory() {
    let pushed = Pushed::new().await;
    let space = &pushed.setup.space;
    let note = "agents/polvo/memory/n.md";
    write(space, note, "First\n");
    checkpoint_space(space, "polvo", "Note", None).unwrap();
    works(&pushed.git(&["pull"]).await);
    write_task(&pushed.clone, "a", "done");
    pushed.commit().await;
    let said = pushed.is_refused_for(|| write(space, note, "First\nSecond\n"));
    assert!(said.contains("unstaged changes"), "{said}");
    let text = std::fs::read_to_string(space.join(note)).unwrap();
    assert_eq!(text, "First\nSecond\n");
    assert!(pushed.changes().is_empty());
}

#[tokio::test]
async fn a_task_that_an_agent_moves_while_git_refuses_the_push_of_it_is_the_agents() {
    let pushed = Pushed::new().await;
    write_task(&pushed.clone, "a", "done");
    pushed.commit().await;
    let said = pushed.is_refused_for(|| write_task(&pushed.setup.space, "a", "doing"));
    assert!(said.contains("unstaged changes"), "{said}");
    assert_eq!(pushed.changes(), ["a doing agent"]);
}

#[tokio::test]
async fn a_task_that_an_agent_makes_while_git_refuses_the_push_of_it_is_the_agents() {
    let pushed = Pushed::new().await;
    write_task(&pushed.clone, "new", "done");
    pushed.commit().await;
    let said = pushed.is_refused_for(|| write_task(&pushed.setup.space, "new", "doing"));
    assert!(said.contains("Could not update working tree"), "{said}");
    assert_eq!(pushed.changes(), ["new doing agent"]);
}

/// Git looks at the files before it writes one, so what an agent writes then is not a part of the
/// push, also when the file of the push starts with it.
#[tokio::test]
async fn what_an_agent_writes_is_not_the_push_because_the_push_starts_with_it() {
    const NOTE: &str = "agents/polvo/memory/n.md";
    const NEW: &str = "tasks/new/new.md";
    let done = "---\nstatus: done\n---\n# Task\n";
    for (path, before, mine, agents, row) in [
        (NEW, None, done, "", Some("new todo agent")),
        (NEW, None, done, "---\n", Some("new todo agent")),
        (NOTE, Some("1\n"), "1\n2\n3\n", "1\n2\n", None),
        (NOTE, Some("1\n2\n"), "1\n2\n3\n", "1\n", None),
        (
            "tasks/a/a.md",
            None,
            "---\nstatus: done\n---\n# Task a\nMore\n",
            "---\nstatus: done\n---\n# Task a\n",
            Some("a done agent"),
        ),
    ] {
        let pushed = Pushed::new().await;
        let space = &pushed.setup.space;
        if let Some(before) = before {
            write(space, path, before);
            checkpoint_space(space, "polvo", "Note", None).unwrap();
            works(&pushed.git(&["pull"]).await);
        }
        write(&pushed.clone, path, mine);
        pushed.commit().await;
        pushed.is_refused_for(|| write(space, path, agents));
        assert_eq!(std::fs::read_to_string(space.join(path)).unwrap(), agents);
        assert_eq!(pushed.changes(), Vec::from_iter(row), "{path}: {agents:?}");
    }
}

/// Git is stopped for real in the middle of a file: killed, and then once more with an error for
/// each write, as with a full disk.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn the_start_of_a_file_that_git_was_stopped_in_is_left_by_the_push() {
    const FULL: &str = "POLVO_TEST_FULL_DISK";
    let full = std::env::var_os(FULL).is_some();
    let pushed = Pushed::new().await;
    let space = &pushed.setup.space;
    write_task(&pushed.clone, "new", "done");
    pushed.commit().await;
    // Git starts this right before it writes the file, and can then write five bytes of it.
    let stop = "prlimit --pid $PPID --fsize=5: && cat";
    git_run(space, &["config", "filter.stop.smudge", stop]).unwrap();
    write(
        space,
        ".git/info/attributes",
        "/tasks/new/new.md filter=stop",
    );
    let error = pushed.try_to_take(|| {}, |_| {}).unwrap_err().to_string();
    let left = std::fs::read_to_string(space.join("tasks/new/new.md")).unwrap();
    assert_eq!(left, "---\ns");
    assert_eq!(space.join(".git/index.lock").exists(), !full, "{error}");
    assert!(
        error.contains("new: tasks/new/new.md (half written)."),
        "{error}"
    );
    assert_eq!(pushed.changes(), ["new todo owner"]);

    if !full {
        // A program that ignores this signal gets an error in its place, and so do those it starts.
        let again = Command::new("sh")
            .args(["-c", r#"trap '' XFSZ; exec "$0" --exact "$1""#])
            .arg(std::env::current_exe().unwrap())
            .arg("the_start_of_a_file_that_git_was_stopped_in_is_left_by_the_push")
            .env(FULL, "1")
            .output()
            .unwrap();
        let said = works(&again);
        assert!(said.contains("1 passed"), "{said}");
    }
}

/// Git that is ended by a signal takes its lock away. The filter leaves the file as a Git that was
/// ended in the middle of it does, and then sends the signal: to the Git that writes the files, or
/// to all of Git that takes the push, as Ctrl-C on a terminal does.
#[tokio::test]
async fn the_start_of_a_file_is_left_by_a_push_whose_git_was_ended_by_a_signal() {
    let ppid = "ps -o ppid= -p";
    let all = format!("r=$({ppid} $PPID); h=$({ppid} $r); kill -INT $h $r $PPID");
    for kill in ["kill -TERM $PPID", "kill -HUP $PPID", &all] {
        let pushed = Pushed::new().await;
        let space = &pushed.setup.space;
        write_task(&pushed.clone, "new", "done");
        pushed.commit().await;
        let stop = format!("printf -- '---\\ns' > tasks/new/new.md; {kill}; cat");
        git_run(space, &["config", "filter.stop.smudge", &stop]).unwrap();
        write(
            space,
            ".git/info/attributes",
            "/tasks/new/new.md filter=stop",
        );
        let error = pushed.try_to_take(|| {}, |_| {});
        let error = error.expect_err(kill).to_string();
        let left = std::fs::read_to_string(space.join("tasks/new/new.md")).unwrap();
        assert_eq!(left, "---\ns", "{kill}");
        assert!(!space.join(".git/index.lock").exists(), "{kill}");
        let named = "new: tasks/new/new.md (half written).";
        assert!(error.contains(named), "{kill}: {error}");
    }
}

/// Git removes the old file and only then writes the new one. The filter runs between the two.
#[tokio::test]
async fn a_file_that_git_had_removed_when_it_was_ended_is_named_as_missing() {
    let pushed = Pushed::new().await;
    let space = &pushed.setup.space;
    write_task(&pushed.clone, "a", "done");
    pushed.commit().await;
    git_run(space, &["config", "filter.stop.smudge", "kill -TERM $PPID"]).unwrap();
    write(space, ".git/info/attributes", "/tasks/a/a.md filter=stop");
    let before = pushed.setup.commit();
    let error = pushed.try_to_take(|| {}, |_| {}).unwrap_err().to_string();
    assert!(!space.join("tasks/a/a.md").exists());
    let restore = format!("restore --source={} --staged --worktree", before.trim());
    let bring_back = format!("`git {restore} <file>`: tasks/a/a.md (missing).");
    assert!(error.contains(&bring_back), "{error}");

    // The step brings it back, also when the end of a turn has committed that it is gone.
    std::fs::remove_file(space.join(".git/info/attributes")).unwrap();
    checkpoint_space(space, "ada", "Work", None).unwrap();
    let restore = restore.split(' ').chain(["tasks/a/a.md"]);
    git_run(space, &restore.collect::<Vec<_>>()).unwrap();
    let task = std::fs::read_to_string(space.join("tasks/a/a.md")).unwrap();
    assert!(task.contains("status: todo"), "{task}");
}

/// As with a full disk: Git writes some of the files and then cannot go on.
#[tokio::test]
async fn what_a_failed_push_leaves_in_the_space_is_the_owners() {
    let pushed = Pushed::new().await;
    write_task(&pushed.clone, "a", "done");
    write(&pushed.clone, "wiki/index.md", "Mine\n");
    pushed.commit().await;
    let wiki = pushed.setup.space.join("wiki");
    let close = format!("chmod a-w '{}'", wiki.display());
    write_program(&pushed.clone.join(".git/hooks/pre-push"), &close);
    let before = pushed.setup.commit();
    let said = fails(&pushed.push().await);
    std::fs::set_permissions(&wiki, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(said.contains("500"), "{said}");
    assert_eq!(pushed.setup.commit(), before);
    assert_eq!(pushed.changes(), ["a done owner"]);
    pushed.started(&["a owner"]).await;
}

/// The log tells the owner what to do on the hub. A file that Git was stopped in counts, and what an
/// agent wrote does not.
#[tokio::test]
async fn the_error_of_a_failed_push_names_what_is_left_and_how_to_take_it_out() {
    let pushed = Pushed::new().await;
    let space = &pushed.setup.space;
    write_task(&pushed.clone, "a", "done");
    write_task(&pushed.clone, "b", "done");
    for note in 10..35 {
        write(&pushed.clone, &format!("wiki/{note}.md"), "A note\n");
    }
    pushed.commit().await;
    // The files as Git leaves them when it is killed, and the task that an agent moves then.
    let stopped = || {
        write(space, ".git/index.lock", "");
        write(space, "tasks/a/a.md", "---\nstatus: do");
        write_task(space, "b", "doing");
        for note in 10..34 {
            write(space, &format!("wiki/{note}.md"), "A note\n");
        }
        write(space, "wiki/34.md", "A no");
    };
    let before = pushed.setup.commit();
    let error = pushed.try_to_take(stopped, |_| {}).unwrap_err().to_string();
    let folder = format!("left in {}.", space.display());
    let restore = format!("restore --source={} --staged --worktree", before.trim());
    let bring_back = format!("`git {restore} <file>`: tasks/a/a.md (half written). Delete");
    for part in [
        folder.as_str(),
        "`git status`",
        bring_back.as_str(),
        "new: wiki/34.md (half written), wiki/10.md, wiki/11.md,",
        "wiki/28.md and 5 more.",
    ] {
        assert!(error.contains(part), "{part:?} is not in {error}");
    }
    assert!(!error.contains("tasks/b"), "{error}");
    assert!(!error.contains("Pull"), "{error}");
    assert_eq!(pushed.changes(), ["b doing agent"]);

    // It works also when the next push or the end of a turn has committed what is left.
    std::fs::remove_file(space.join(".git/index.lock")).unwrap();
    checkpoint_space(space, "ada", "Work", None).unwrap();
    let restore = restore.split(' ').chain(["tasks/a/a.md"]);
    git_run(space, &restore.collect::<Vec<_>>()).unwrap();
    let task = std::fs::read_to_string(space.join("tasks/a/a.md")).unwrap();
    assert!(task.contains("status: todo"), "{task}");
}

/// The tasks of a space, without the time.
fn board(answer: &Value) -> Vec<Value> {
    let mut tasks = answer["tasks"].as_array().unwrap().clone();
    for task in &mut tasks {
        task.as_object_mut().unwrap().remove("updated_at");
    }
    tasks.sort_by_key(|task| task["id"].to_string());
    tasks
}

#[tokio::test]
async fn an_odd_task_file_looks_as_if_an_agent_wrote_it() {
    let pushed = Pushed::new().await;
    let write_odd = |space: &Path| {
        write_task(space, "a", "paused");
        let long = "key: value\n".repeat(200_000);
        let huge = format!("---\n{long}status: done\n---\n# Huge\n");
        write(space, "tasks/huge/huge.md", huge);
        let open = format!("---\nstatus: done\n{long}");
        write(space, "tasks/open/open.md", open);
        write(
            space,
            "tasks/bytes/bytes.md",
            b"---\nstatus: \xff\n---\n# \xfe\n",
        );
        for id in ["Not an id! '\"$(id)", "line\nbreak", "語", "-rf", "%2e%2e"] {
            write_task(space, id, "doing");
        }
        write_task(space, ".hidden", "done");
        write(space, "tasks/loose.md", "---\nstatus: done\n---\n");
        write(space, "tasks/other/name.md", "---\nstatus: done\n---\n");
        write(space, "tasks/folder/folder.md/x.md", "x\n");
    };
    write_odd(&pushed.clone);
    pushed.commit().await;
    works(&pushed.push().await);
    let shown = board(&pushed.owner_gets("tasks").await);
    let rows = pushed.changes();
    assert_eq!(
        rows,
        [
            "%2e%2e doing owner",
            "-rf doing owner",
            "Not an id! '\"$(id) doing owner",
            "bytes todo owner",
            "huge done owner",
            "line\nbreak doing owner",
            "open todo owner",
            "語 doing owner",
        ]
    );
    pushed.started(&["huge owner"]).await;

    let agents = Pushed::new().await;
    write_odd(&agents.setup.space);
    let space_id = agents.setup.space_id.as_str().into();
    let _ = note_tasks_of_space(&agents.setup.hub.storage, &space_id);
    assert_eq!(board(&agents.owner_gets("tasks").await), shown);
    let rows = rows.iter().map(|row| row.replace(" owner", " agent"));
    assert_eq!(agents.changes(), rows.collect::<Vec<_>>());
}

#[tokio::test]
async fn an_open_page_hears_of_a_push_and_finds_all_of_it() {
    let pushed = Pushed::new().await;
    let links = "wiki/links?path=index.md";
    // Asked before, so that an old answer that was kept would show.
    let before = pushed.owner_gets(links).await.to_string();
    assert!(!before.contains("pushed.md"), "{before}");
    pushed.owner_gets("wiki/search?q=xylophone").await;
    let hub = &pushed.setup.hub;
    let events = format!("{}/api/v1/spaces/{}/events", hub.url, pushed.setup.space_id);
    let events = Client::new().get(events).bearer_auth(&hub.install_key);
    let mut events = events.send().await.unwrap();
    // The watch starts with the page; it says nothing of what changed before it was ready.
    tokio::time::sleep(Duration::from_secs(1)).await;

    write_task(&pushed.clone, "a", "doing");
    let note = "# Pushed\n\nA xylophone. See [[index]].\n";
    write(&pushed.clone, "wiki/pushed.md", note);
    pushed.commit().await;
    works(&pushed.push().await);

    let mut heard = String::new();
    while !heard.contains("files.changed") || !heard.contains("tasks.changed") {
        let part = tokio::time::timeout(Duration::from_secs(10), events.chunk());
        let part = part.await.expect("both events").unwrap().unwrap();
        heard += &String::from_utf8_lossy(&part);
    }
    let board = board(&pushed.owner_gets("tasks").await);
    assert_eq!(board[0]["status"], "doing");
    for path in ["files?root=wiki", links, "wiki/search?q=xylophone"] {
        let found = pushed.owner_gets(path).await.to_string();
        assert!(found.contains("pushed.md"), "{path}: {found}");
    }
}
