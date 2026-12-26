//! Which run a change of a task's status is given to, and above all when it is given to none.

mod support;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use http::StatusCode;
use polvo::runtime::{Runtime, RuntimeEvent, TurnRequest};
use polvo::spaces::task_changes::note_tasks_of_space;
use polvo::types::{RunId, RunOutcome, ThreadId};
use rusqlite::Connection;
use serde_json::{Value, json};
use support::{Fixture, wait_until};
use tokio::sync::{Notify, mpsc};

/// An agent that does what its message says, one line at a time:
/// `call <command>` starts a tool call and `finish <command>` ends it, `announce <command>` starts it
/// before its command is known, `move <task> <status>` writes the file, `wait` waits for the test, and
/// `end <outcome>` ends the turn.
#[derive(Default)]
struct Worker {
    go_on: Notify,
}

#[async_trait]
impl Runtime for Worker {
    async fn run_turn(&self, req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>) {
        sink.send(RuntimeEvent::RunStarted).await.unwrap();
        let mut outcome = RunOutcome::Succeeded;
        for line in req.text.lines() {
            let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
            let tool_call_id = format!("{} {rest}", req.run_id);
            match word {
                "call" | "announce" => {
                    let input = match word {
                        "call" => json!({ "command": rest }),
                        _ => json!({ "description": "Terminal" }),
                    };
                    let name = "bash".to_string();
                    let started = RuntimeEvent::ToolStarted {
                        tool_call_id,
                        name,
                        input,
                    };
                    sink.send(started).await.unwrap();
                }
                "finish" => {
                    let finished = RuntimeEvent::ToolFinished {
                        tool_call_id,
                        is_error: false,
                        output: String::new(),
                        images: Vec::new(),
                    };
                    sink.send(finished).await.unwrap();
                }
                "move" => {
                    let (id, status) = rest.split_once(' ').unwrap();
                    write_task(&req.project_dir, id, status);
                }
                "wait" => self.go_on.notified().await,
                "end" => outcome = RunOutcome::try_from(rest).unwrap(),
                _ => panic!("{line}"),
            }
        }
        let error = None;
        let _ = sink
            .send(RuntimeEvent::RunFinished { outcome, error })
            .await;
    }

    async fn cancel(&self, _run_id: &RunId) {}
}

fn write_task(space_dir: impl AsRef<std::path::Path>, id: &str, status: &str) {
    let folder = space_dir.as_ref().join("tasks").join(id);
    std::fs::create_dir_all(&folder).unwrap();
    let text = format!("---\nstatus: {status}\n---\n# The task {id}\n");
    std::fs::write(folder.join(format!("{id}.md")), text).unwrap();
}

fn setup() -> (Fixture, Arc<Worker>) {
    let worker = Arc::new(Worker::default());
    (Fixture::with_runtime(worker.clone()), worker)
}

fn database(fx: &Fixture) -> Connection {
    Connection::open(fx.services.data_dir.join("polvo.sqlite3")).unwrap()
}

/// Every row in order: the task, its status, who changed it, and the title of the chat it is linked to.
fn changes(fx: &Fixture) -> Vec<String> {
    database(fx)
        .prepare(
            "SELECT task_id || ' ' || status || ' ' || actor || COALESCE(' ' || threads.title, '')
             FROM task_changes LEFT JOIN threads ON threads.id = thread_id
             WHERE (run_id IS NULL) = (thread_id IS NULL) ORDER BY task_changes.id",
        )
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn chat(fx: &Fixture, title: &str) -> ThreadId {
    let polvo = "polvo".into();
    let thread = fx.storage.create_thread(&fx.space_id, &polvo, title);
    thread.unwrap().id
}

/// Starts a turn, and waits until its tool calls are saved.
async fn start(fx: &Fixture, thread_id: &ThreadId, text: &str) {
    let id = uuid::Uuid::new_v4().to_string().into();
    let (space_id, storage) = (&fx.space_id, &fx.storage);
    let queued = storage
        .enqueue_send(space_id, "owner", &id, thread_id, text, "hash")
        .unwrap();
    let before = tools(fx, thread_id);
    let calls = text.lines().filter(|line| line.starts_with("call"));
    let expected = before + calls.count();
    fx.turns.start(space_id, thread_id, text.into(), queued);
    wait_until(Duration::from_secs(5), || tools(fx, thread_id) == expected).await;
}

fn tools(fx: &Fixture, thread_id: &ThreadId) -> usize {
    let snapshot = fx.storage.get_thread_snapshot(&fx.space_id, thread_id);
    let runs = snapshot.unwrap().tools;
    runs.len()
}

async fn ended(fx: &Fixture, thread_id: &ThreadId) {
    // A turn with hundreds of tool calls takes long on a slow disk.
    wait_until(Duration::from_secs(60), || {
        let snapshot = fx.storage.get_thread_snapshot(&fx.space_id, thread_id);
        let runs = snapshot.unwrap().runs;
        runs.iter().all(|run| run.finished_at.is_some())
    })
    .await;
}

async fn turn(fx: &Fixture, thread_id: &ThreadId, text: &str) {
    start(fx, thread_id, text).await;
    ended(fx, thread_id).await;
}

/// Changes a task as the owner does in the app.
async fn owner_moves(fx: &Fixture, id: &str, status: &str) {
    let uri = format!("/api/v1/spaces/{}/file", fx.space_id);
    let path = format!("{id}/{id}.md");
    let query = format!("{uri}?root=tasks&path={path}");
    let (_, file) = fx.http("GET", &query, None).await;
    let text = format!("---\nstatus: {status}\n---\n# The task {id}\n");
    let (method, revision) = match file["revision"].as_str() {
        Some(revision) => ("PUT", json!(revision)),
        None => ("POST", Value::Null),
    };
    let body =
        json!({ "root": "tasks", "path": path, "text": text, "expected_revision": revision });
    let (code, answer) = fx.http(method, &uri, Some(body)).await;
    assert_eq!(code, StatusCode::OK, "{answer}");
}

async fn chats(fx: &Fixture, id: &str) -> Value {
    let uri = format!("/api/v1/spaces/{}/tasks", fx.space_id);
    let (_, list) = fx.http("GET", &uri, None).await;
    let tasks = list["tasks"].as_array().unwrap();
    let task = tasks.iter().find(|task| task["id"] == id).unwrap();
    task["chats"].clone()
}

fn note(fx: &Fixture) {
    let _ = note_tasks_of_space(&fx.storage, &fx.space_id);
}

const NAME_A: &str = "call sed -i s/todo/doing/ /workspace/tasks/a/a.md";

#[tokio::test]
async fn a_run_that_names_the_task_gets_its_change_however_it_ends() {
    let (fx, _) = setup();
    for outcome in ["succeeded", "failed", "cancelled"] {
        write_task(&fx.space_dir, "a", "todo");
        note(&fx);
        let thread_id = chat(&fx, outcome);
        turn(
            &fx,
            &thread_id,
            &format!("{NAME_A}\nmove a doing\nend {outcome}"),
        )
        .await;
    }
    assert_eq!(
        changes(&fx),
        [
            "a todo agent",
            "a doing polvo succeeded",
            "a todo agent",
            "a doing polvo failed",
            "a todo agent",
            "a doing polvo cancelled",
        ]
    );
}

#[tokio::test]
async fn more_tool_calls_than_the_queue_holds_are_all_read() {
    let (fx, _) = setup();
    write_task(&fx.space_dir, "a", "todo");
    note(&fx);
    let others: String = (0..200).map(|n| format!("call ls {n}\n")).collect();
    let text = format!("{others}{NAME_A}\nmove a doing");
    start_only(&fx, &text);
    ended(&fx, &fx.thread_id).await;
    assert_eq!(changes(&fx), ["a todo agent", "a doing polvo Chat"]);
}

#[tokio::test]
async fn what_a_run_does_to_one_task_between_two_looks_is_one_change() {
    let (fx, _) = setup();
    write_task(&fx.space_dir, "a", "todo");
    let text = format!("{NAME_A}\nmove a doing\nmove a done");
    turn(&fx, &fx.thread_id, &text).await;
    assert_eq!(changes(&fx), ["a todo agent", "a done polvo Chat"]);
}

#[tokio::test]
async fn one_run_is_linked_to_every_task_it_moves_and_names() {
    let (fx, _) = setup();
    for id in ["a", "b", "a-page"] {
        write_task(&fx.space_dir, id, "todo");
    }
    note(&fx);
    let text = format!("{NAME_A}\ncall rm -r tasks/b\nmove a done\nmove b done\nmove a-page done");
    turn(&fx, &fx.thread_id, &text).await;
    let mut noted = changes(&fx).split_off(3);
    noted.sort();
    // The run named `a`, and never `a-page`.
    assert_eq!(
        noted,
        [
            "a done polvo Chat",
            "a-page done agent",
            "b done polvo Chat"
        ]
    );
}

#[tokio::test]
async fn a_command_without_names_links_nothing() {
    let (fx, _) = setup();
    write_task(&fx.space_dir, "a", "todo");
    let text = "call sed -i s/todo/done/ /workspace/tasks/*/*.md\nmove a done";
    turn(&fx, &fx.thread_id, text).await;
    assert_eq!(changes(&fx), ["a todo agent", "a done agent"]);
    assert_eq!(chats(&fx, "a").await, Value::Null);
}

#[tokio::test]
async fn of_two_runs_that_overlap_only_the_one_that_names_the_task_can_get_it() {
    let (fx, worker) = setup();
    write_task(&fx.space_dir, "a", "todo");
    note(&fx);
    let (first, second) = (chat(&fx, "First"), chat(&fx, "Second"));
    start(
        &fx,
        &second,
        &format!("move a doing\n{NAME_A}\nwait\nmove a done"),
    )
    .await;
    turn(&fx, &first, "call ls").await;
    // The first one ends while the task is in doing, and did not do it.
    let after_first = ["a todo agent", "a doing polvo Second"];
    assert_eq!(changes(&fx), after_first);
    worker.go_on.notify_one();
    ended(&fx, &second).await;
    assert_eq!(changes(&fx).last().unwrap(), "a done polvo Second");
}

#[tokio::test]
async fn two_active_runs_that_name_the_task_link_nothing() {
    let (fx, worker) = setup();
    write_task(&fx.space_dir, "a", "todo");
    note(&fx);
    let (reader, writer) = (chat(&fx, "Reader"), chat(&fx, "Writer"));
    let text = format!("{NAME_A}\nwait\nmove a doing\nwait\nmove a done");
    start(&fx, &writer, &text).await;
    start(&fx, &reader, "call cat tasks/a/a.md\nwait").await;
    // The one that has waited the longest goes on first.
    worker.go_on.notify_one();
    let file = fx.space_dir.join("tasks/a/a.md");
    let text = || std::fs::read_to_string(&file).unwrap();
    wait_until(Duration::from_secs(5), || text().contains("doing")).await;
    worker.go_on.notify_one();
    ended(&fx, &reader).await;
    assert_eq!(changes(&fx), ["a todo agent", "a doing agent"]);
    // The reader is gone by now.
    worker.go_on.notify_one();
    ended(&fx, &writer).await;
    assert_eq!(changes(&fx).last().unwrap(), "a done polvo Writer");
}

#[tokio::test]
async fn a_move_of_the_owner_is_the_owners_while_an_agent_works_on_the_task() {
    let (fx, worker) = setup();
    write_task(&fx.space_dir, "a", "todo");
    write_task(&fx.space_dir, "b", "todo");
    let text = format!("move a doing\n{NAME_A}\ncall cat tasks/b/b.md\nwait");
    start(&fx, &fx.thread_id, &text).await;
    owner_moves(&fx, "b", "doing").await;
    // The save finds what the agent did before it, and does not take it for the owner's.
    owner_moves(&fx, "a", "done").await;
    owner_moves(&fx, "new", "todo").await;
    worker.go_on.notify_one();
    ended(&fx, &fx.thread_id).await;
    let uri = format!("/api/v1/spaces/{}/tasks/b", fx.space_id);
    let (code, _) = fx.http("DELETE", &uri, None).await;
    assert_eq!(code, StatusCode::NO_CONTENT);
    let noted = changes(&fx).split_off(2);
    assert_eq!(
        noted,
        [
            "a doing polvo Chat",
            "b doing owner",
            "a done owner",
            "new todo owner",
            "b deleted owner",
        ]
    );
}

#[tokio::test]
async fn a_change_by_hand_before_a_run_is_not_the_runs() {
    let (fx, _) = setup();
    write_task(&fx.space_dir, "a", "todo");
    note(&fx);
    write_task(&fx.space_dir, "a", "done");
    turn(&fx, &fx.thread_id, "call cat tasks/a/a.md").await;
    assert_eq!(changes(&fx), ["a todo agent", "a done agent"]);
}

#[tokio::test]
async fn the_tasks_of_an_existing_space_are_a_start_and_no_changes() {
    let (fx, _) = setup();
    write_task(&fx.space_dir, "a", "doing");
    // An earlier version was stopped during this run.
    let (space_id, thread_id) = (&fx.space_id, &fx.thread_id);
    let id = "before".into();
    let run = fx
        .storage
        .enqueue_send(space_id, "owner", &id, thread_id, "hi", "hash")
        .unwrap();
    let call =
        json!({ "tool_call_id": "t", "name": "bash", "input": { "command": "cat tasks/a/a.md" } });
    let run_id = Some(&run.ack.run_id);
    fx.storage
        .record_simple_event(space_id, thread_id, run_id, "tool.started", &call)
        .unwrap();
    note(&fx);
    note(&fx);
    assert_eq!(changes(&fx), ["a doing agent"]);

    // At a later start, what the interrupted run did is its own.
    write_task(&fx.space_dir, "a", "done");
    note(&fx);
    fx.storage.mark_interrupted_on_startup().unwrap();
    assert_eq!(changes(&fx), ["a doing agent", "a done polvo Chat"]);
}

#[tokio::test]
async fn the_first_task_of_a_new_space_is_linked_to_the_run_that_made_it() {
    let (fx, _) = setup();
    turn(&fx, &fx.thread_id, &format!("{NAME_A}\nmove a doing")).await;
    assert_eq!(changes(&fx), ["a doing polvo Chat"]);
}

#[tokio::test]
async fn a_space_whose_folder_is_away_keeps_its_tasks() {
    let (fx, _) = setup();
    write_task(&fx.space_dir, "a", "doing");
    note(&fx);
    let away = fx.space_dir.with_extension("away");
    std::fs::rename(&fx.space_dir, &away).unwrap();
    note(&fx);
    std::fs::rename(&away, &fx.space_dir).unwrap();
    note(&fx);
    assert_eq!(changes(&fx), ["a doing agent"]);
}

#[tokio::test]
async fn a_task_lists_its_chats_once_with_the_latest_first() {
    let (fx, _) = setup();
    write_task(&fx.space_dir, "a", "todo");
    let (old, new) = (chat(&fx, "Old"), chat(&fx, "New"));
    let doing = format!("{NAME_A}\nmove a doing");
    let done = format!("{NAME_A}\nmove a done");
    turn(&fx, &old, &doing).await;
    turn(&fx, &new, &done).await;
    turn(&fx, &old, &doing).await;
    let list = chats(&fx, "a").await;
    let rows = list.as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["title"], "Old");
    assert_eq!(rows[0]["thread_id"], json!(old));
    assert_eq!(rows[0]["agent_id"], "polvo");
    assert_eq!(rows[1]["title"], "New");

    // The change stays when its chat goes.
    fx.storage.delete_thread(&fx.space_id, &old).unwrap();
    let list = chats(&fx, "a").await;
    assert_eq!(list[0]["thread_id"], json!(old));
    assert_eq!(list[0]["title"], Value::Null);

    // Another task with the same name starts without them.
    std::fs::remove_dir_all(fx.space_dir.join("tasks/a")).unwrap();
    note(&fx);
    write_task(&fx.space_dir, "a", "todo");
    note(&fx);
    assert_eq!(chats(&fx, "a").await, Value::Null);
}

#[tokio::test]
async fn a_failure_to_note_a_change_fails_nothing_and_is_caught_up() {
    let (fx, _) = setup();
    write_task(&fx.space_dir, "a", "todo");
    note(&fx);
    let db = database(&fx);
    db.execute_batch("ALTER TABLE task_changes RENAME TO away")
        .unwrap();
    owner_moves(&fx, "a", "doing").await;
    turn(&fx, &fx.thread_id, NAME_A).await;
    let snapshot = fx.storage.get_thread_snapshot(&fx.space_id, &fx.thread_id);
    assert_eq!(
        snapshot.unwrap().runs[0].outcome,
        Some(RunOutcome::Succeeded)
    );
    db.execute_batch("ALTER TABLE away RENAME TO task_changes")
        .unwrap();
    note(&fx);
    assert_eq!(changes(&fx), ["a todo agent", "a doing agent"]);
}

async fn noted(fx: &Fixture, expected: &[&str]) {
    let same = || changes(fx) == expected;
    let limit = Duration::from_secs(5);
    let waited = tokio::time::timeout(limit, async {
        while !same() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    });
    let _ = waited.await;
    assert_eq!(changes(fx), expected);
}

fn is_active(fx: &Fixture, thread_id: &ThreadId) -> bool {
    let snapshot = fx.storage.get_thread_snapshot(&fx.space_id, thread_id);
    snapshot.unwrap().runs[0].finished_at.is_none()
}

#[tokio::test]
async fn a_change_is_linked_while_the_run_still_works_and_each_one_has_its_time() {
    let (fx, worker) = setup();
    write_task(&fx.space_dir, "a", "todo");
    note(&fx);
    let mut events = fx.storage.event_streams.subscribe(&fx.space_id);
    let finish = NAME_A.replace("call", "finish");
    let text = format!(
        "{NAME_A}\nmove a doing\n{finish}\nwait\ncall rm tasks/a/old\nmove a done\nfinish rm tasks/a/old\nwait"
    );
    let thread_id = &fx.thread_id;
    start_only(&fx, &text);

    noted(&fx, &["a todo agent", "a doing polvo Chat"]).await;
    assert!(is_active(&fx, thread_id));
    assert_eq!(chats(&fx, "a").await[0]["thread_id"], json!(thread_id));
    // The page that shows the task hears of it.
    let told = tokio::time::timeout(Duration::from_secs(5), async {
        while events.recv().await.unwrap().kind != "tasks.changed" {}
    });
    told.await.unwrap();

    tokio::time::sleep(Duration::from_millis(20)).await;
    worker.go_on.notify_one();
    noted(
        &fx,
        &["a todo agent", "a doing polvo Chat", "a done polvo Chat"],
    )
    .await;
    assert!(is_active(&fx, thread_id));
    let times: i64 = database(&fx)
        .query_row(
            "SELECT COUNT(DISTINCT created_at) FROM task_changes WHERE run_id IS NOT NULL",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(times, 2);
    worker.go_on.notify_one();
    ended(&fx, thread_id).await;
    assert_eq!(changes(&fx).len(), 3);
}

#[tokio::test]
async fn parallel_calls_and_a_late_command_are_linked_when_their_own_call_ends() {
    let (fx, worker) = setup();
    for id in ["a", "b"] {
        write_task(&fx.space_dir, id, "todo");
    }
    note(&fx);
    // The command of the second call comes later, and the first call to end is about no task.
    let b = "cat tasks/b/b.md";
    let a = NAME_A.strip_prefix("call ").unwrap();
    let text = format!(
        "{NAME_A}\nannounce {b}\ncall ls\nfinish ls\ncall {b}\nmove b doing\nfinish {b}\nwait\nmove a doing\nfinish {a}\nwait"
    );
    start_only(&fx, &text);
    noted(&fx, &["a todo agent", "b todo agent", "b doing polvo Chat"]).await;
    worker.go_on.notify_one();
    noted(
        &fx,
        &[
            "a todo agent",
            "b todo agent",
            "b doing polvo Chat",
            "a doing polvo Chat",
        ],
    )
    .await;
    assert!(is_active(&fx, &fx.thread_id));
    worker.go_on.notify_one();
    ended(&fx, &fx.thread_id).await;
}

#[tokio::test]
async fn a_run_that_only_read_the_task_keeps_the_link_from_the_one_that_moves_it() {
    let (fx, worker) = setup();
    write_task(&fx.space_dir, "a", "todo");
    note(&fx);
    let (reader, writer) = (chat(&fx, "Reader"), chat(&fx, "Writer"));
    start(
        &fx,
        &reader,
        "call cat tasks/a/a.md\nfinish cat tasks/a/a.md\nwait",
    )
    .await;
    let finish = NAME_A.replace("call", "finish");
    start(
        &fx,
        &writer,
        &format!("{NAME_A}\nmove a doing\n{finish}\nwait"),
    )
    .await;
    noted(&fx, &["a todo agent", "a doing agent"]).await;
    worker.go_on.notify_waiters();
    ended(&fx, &reader).await;
    ended(&fx, &writer).await;
    assert_eq!(changes(&fx), ["a todo agent", "a doing agent"]);
}

#[tokio::test]
async fn a_look_that_waits_does_not_hold_up_the_events_of_the_run() {
    let (fx, worker) = setup();
    write_task(&fx.space_dir, "a", "todo");
    note(&fx);
    let finish = NAME_A.replace("call", "finish");
    let text = format!("wait\n{NAME_A}\nmove a doing\n{finish}\ncall ls\nwait");
    start_only(&fx, &text);
    wait_until(Duration::from_secs(5), || {
        let snapshot = fx.storage.get_thread_snapshot(&fx.space_id, &fx.thread_id);
        snapshot.unwrap().runs[0].started_at.is_some()
    })
    .await;

    let (locked, is_locked) = std::sync::mpsc::channel();
    let (unlock, unlocked) = std::sync::mpsc::channel::<()>();
    let root = fx.space_dir.clone();
    let holder = std::thread::spawn(move || {
        let _guard = polvo::spaces::lock::lock_agent_files(&root);
        locked.send(()).unwrap();
        let _ = unlocked.recv();
    });
    is_locked.recv().unwrap();
    worker.go_on.notify_one();
    wait_until(Duration::from_secs(5), || tools(&fx, &fx.thread_id) == 2).await;
    assert_eq!(changes(&fx), ["a todo agent"]);
    unlock.send(()).unwrap();
    holder.join().unwrap();
    noted(&fx, &["a todo agent", "a doing polvo Chat"]).await;
    worker.go_on.notify_one();
    ended(&fx, &fx.thread_id).await;
}

/// Starts a turn in the chat of the fixture and waits for nothing.
fn start_only(fx: &Fixture, text: &str) {
    let id = uuid::Uuid::new_v4().to_string().into();
    let (space_id, thread_id) = (&fx.space_id, &fx.thread_id);
    let queued = fx
        .storage
        .enqueue_send(space_id, "owner", &id, thread_id, text, "hash");
    fx.turns
        .start(space_id, thread_id, text.into(), queued.unwrap());
}
