//! A task that moves to done starts the workflow that is on for it, whoever moved it, but never
//! when a workflow did.

mod support;

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use http::StatusCode;
use polvo::extensions::write_built_in;
use polvo::runtime::team_tools::WorkflowCall;
use polvo::runtime::{Runtime, RuntimeEvent, TurnRequest};
use polvo::spaces::task_changes::note_tasks_of_space;
use polvo::storage::{DoneTask, Storage};
use polvo::turns::Turns;
use polvo::types::{RunId, RunOutcome, ThreadId};
use polvo::workflows::{self, TURN_HOOKS, dispatch_events, save_tasks_done};
use rusqlite::Connection;
use sandcrab_workflow::{RunFilter, RunRecord};
use serde_json::{Value, json};
use support::{Fixture, wait_until};
use tokio::sync::{Notify, mpsc};

const SOON: Duration = Duration::from_secs(60);
const ANSWER: &str = "steps: [{ id: answer, type: agent_turn, with: { chat: origin } }]";

/// An agent that does what the lines of its prompt say: `move <task>` moves a task to done with a
/// tool call that names it, `slip <task>` with one that does not, and `wait` waits for the test.
#[derive(Default)]
struct Worker {
    go_on: Notify,
    prompts: Mutex<Vec<String>>,
}

#[async_trait]
impl Runtime for Worker {
    async fn run_turn(&self, req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>) {
        self.prompts.lock().unwrap().push(req.text.clone());
        sink.send(RuntimeEvent::RunStarted).await.unwrap();
        for line in req.text.lines() {
            let (word, id) = line.split_once(' ').unwrap_or((line, ""));
            let command = match word {
                "move" => format!("sed -i s/todo/done/ tasks/{id}/{id}.md"),
                "slip" => "sed -i s/todo/done/ tasks/*/*.md".to_string(),
                "wait" => {
                    self.go_on.notified().await;
                    continue;
                }
                _ => continue,
            };
            let tool_call_id = format!("{} {line}", req.run_id);
            let started = RuntimeEvent::ToolStarted {
                tool_call_id: tool_call_id.clone(),
                name: "bash".to_string(),
                input: json!({ "command": command }),
            };
            sink.send(started).await.unwrap();
            // The server takes the next event only after it saved the call. Before that, a look at
            // the tasks could not tell whose change this is.
            sink.send(RuntimeEvent::RunStarted).await.unwrap();
            while sink.capacity() < sink.max_capacity() {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            write_task(Path::new(&req.project_dir), id, "done");
            let finished = RuntimeEvent::ToolFinished {
                tool_call_id,
                is_error: false,
                output: String::new(),
                images: Vec::new(),
            };
            sink.send(finished).await.unwrap();
        }
        let finished = RuntimeEvent::RunFinished {
            outcome: RunOutcome::Succeeded,
            error: None,
        };
        let _ = sink.send(finished).await;
    }

    async fn cancel(&self, _run_id: &RunId) {}
}

fn text_of(id: &str, status: &str) -> String {
    format!("---\nstatus: {status}\n---\n# Task {id}\n")
}

fn write_task(space_dir: &Path, id: &str, status: &str) {
    let folder = space_dir.join("tasks").join(id);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(format!("{id}.md")), text_of(id, status)).unwrap();
}

/// A space with the tasks `a`, `b` and `c` to do, that Polvo has looked at, and with `workflow` on
/// for a task that is done.
async fn setup(workflow: &str) -> (Fixture, Arc<Worker>) {
    let worker = Arc::new(Worker::default());
    let fx = Fixture::with_runtime(worker.clone());
    write_built_in(&fx.services.data_dir).unwrap();
    for id in ["a", "b", "c"] {
        write_task(&fx.space_dir, id, "todo");
    }
    note(&fx);
    let dir = fx.space_dir.join("workflows");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("answer.yaml"), workflow).unwrap();
    let uri = format!(
        "/api/v1/spaces/{}/extensions/polvo/events/polvo.task-done/workflows/answer",
        fx.space_id
    );
    let (_, read) = fx.http("GET", &format!("{uri}?agent_id=polvo"), None).await;
    let body = json!({ "agent_id": "polvo", "sha256": read["sha256"] });
    let (status, answer) = fx.http("PUT", &uri, Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    (fx, worker)
}

/// What `main` does at the start, and a turn before and after it.
fn note(fx: &Fixture) {
    let done = note_tasks_of_space(&fx.storage, &fx.space_id);
    fx.turns.tasks_done(&fx.space_id, &done);
}

fn dispatch(fx: &Fixture) {
    tokio::spawn(dispatch_events(fx.turns.clone()));
}

fn chat(fx: &Fixture) -> ThreadId {
    let thread = fx
        .storage
        .create_thread(&fx.space_id, &"polvo".into(), "Chat");
    thread.unwrap().id
}

/// The owner sends a message to a chat.
fn send(fx: &Fixture, thread_id: &ThreadId, text: &str) {
    let id = uuid::Uuid::new_v4().to_string().into();
    let queued = fx
        .storage
        .enqueue_send(&fx.space_id, "owner", &id, thread_id, text, "hash")
        .unwrap();
    fx.turns.start(&fx.space_id, thread_id, text.into(), queued);
}

async fn ended(fx: &Fixture, thread_id: &ThreadId) {
    wait_until(SOON, || {
        let snapshot = fx.storage.get_thread_snapshot(&fx.space_id, thread_id);
        let runs = snapshot.unwrap().runs;
        !runs.is_empty() && runs.iter().all(|run| run.finished_at.is_some())
    })
    .await;
}

/// Saves the file of a task as the owner does in the app.
async fn owner_moves(fx: &Fixture, id: &str, status: &str) {
    let uri = format!("/api/v1/spaces/{}/file", fx.space_id);
    let path = format!("{id}/{id}.md");
    let (_, file) = fx
        .http("GET", &format!("{uri}?root=tasks&path={path}"), None)
        .await;
    let body = json!({
        "root": "tasks", "path": path, "text": text_of(id, status),
        "expected_revision": file["revision"],
    });
    let (code, answer) = fx.http("PUT", &uri, Some(body)).await;
    assert_eq!(code, StatusCode::OK, "{answer}");
}

fn db(fx: &Fixture) -> Connection {
    Connection::open(fx.services.data_dir.join("polvo.sqlite3")).unwrap()
}

/// How many events were raised, and how many of them are done.
fn events(fx: &Fixture) -> (usize, usize) {
    let sql = "SELECT COUNT(*), COUNT(*) FILTER (WHERE state = 'done') FROM received_events";
    db(fx)
        .query_row(sql, [], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
}

/// Waits until `count` events were raised and all their runs have ended.
async fn all_done(fx: &Fixture, count: usize) {
    wait_until(SOON, || {
        let engine = fx.turns.workflows().unwrap();
        let unfinished = RunFilter {
            unfinished: true,
            ..RunFilter::default()
        };
        events(fx) == (count, count) && engine.runs(&unfinished).unwrap().is_empty()
    })
    .await;
}

/// How many tasks Polvo has written down as done.
fn noted_done(fx: &Fixture) -> usize {
    let sql = "SELECT COUNT(*) FROM task_changes WHERE status = 'done'";
    db(fx).query_row(sql, [], |row| row.get(0)).unwrap()
}

/// The runs that events started, in the order they started.
fn runs(turns: &Turns) -> Vec<RunRecord> {
    let mut runs = turns
        .workflows()
        .unwrap()
        .runs(&RunFilter::default())
        .unwrap();
    runs.reverse();
    runs
}

/// The task and who moved it, for each run, sorted.
fn started(turns: &Turns) -> Vec<String> {
    let name = |run: &RunRecord| {
        let data = &run.input["data"];
        format!(
            "{} {}",
            data["task"].as_str().unwrap(),
            data["actor"].as_str().unwrap()
        )
    };
    let mut names: Vec<_> = runs(turns).iter().map(name).collect();
    names.sort();
    names
}

#[tokio::test]
async fn the_owner_moves_a_task_to_done_and_its_workflow_runs() {
    let (fx, worker) = setup(ANSWER).await;
    dispatch(&fx);
    owner_moves(&fx, "a", "doing").await;
    owner_moves(&fx, "a", "done").await;
    // A save that leaves the status alone moves nothing.
    owner_moves(&fx, "a", "done").await;
    all_done(&fx, 1).await;

    let row: i64 = db(&fx)
        .query_row(
            "SELECT id FROM task_changes WHERE status = 'done'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let input = runs(&fx.turns)[0].input.clone();
    assert_eq!(input["event"], "polvo.task-done");
    assert_eq!(input["id"], row.to_string());
    assert_eq!(input["from"], "owner");
    assert_eq!(
        input["data"],
        json!({ "task": "a", "title": "Task a", "status": "done", "actor": "owner" })
    );
    // An agent can write a title, so it is no instruction.
    let prompt = worker.prompts.lock().unwrap().pop().unwrap();
    assert!(prompt.starts_with("A message from outside Polvo"));
    let quoted = "\n> The task \"Task a\" (a) moved to done. Moved by: owner.";
    assert!(prompt.ends_with(quoted), "{prompt}");

    // The same task again goes on in its chat.
    owner_moves(&fx, "a", "todo").await;
    owner_moves(&fx, "a", "done").await;
    all_done(&fx, 2).await;
    let runs = runs(&fx.turns);
    assert_eq!(runs[0].origin, runs[1].origin);
}

#[tokio::test]
async fn a_turn_of_an_agent_that_ends_two_tasks_starts_two_runs_in_two_chats() {
    let (fx, _) = setup(ANSWER).await;
    dispatch(&fx);
    send(&fx, &fx.thread_id, "move a\nmove b");
    ended(&fx, &fx.thread_id).await;
    all_done(&fx, 2).await;
    assert_eq!(started(&fx.turns), ["a polvo", "b polvo"]);
    let chats = runs(&fx.turns);
    assert_ne!(chats[0].origin, chats[1].origin);

    // It is not certain who moved this one, and no workflow is at work.
    let other = chat(&fx);
    send(&fx, &other, "slip c");
    ended(&fx, &other).await;
    all_done(&fx, 3).await;
    assert_eq!(started(&fx.turns)[2], "c agent");
}

#[tokio::test]
async fn what_the_run_of_an_event_moves_starts_nothing() {
    let workflow = "steps:
  - { id: here, type: agent_turn, with: { chat: origin, task: move b } }
  - { id: there, type: agent_turn, depends_on: [here], with: { agent: polvo, task: slip c } }
";
    let (fx, _) = setup(workflow).await;
    dispatch(&fx);
    owner_moves(&fx, "a", "done").await;
    all_done(&fx, 1).await;
    assert_eq!(noted_done(&fx), 3);

    // Nor does a later turn in the chat of the event, also when the owner asks for it.
    let origin = runs(&fx.turns)[0].origin.clone().unwrap();
    let chat = origin.strip_prefix("event:").unwrap().into();
    write_task(&fx.space_dir, "b", "todo");
    note(&fx);
    send(&fx, &chat, "move b");
    ended(&fx, &chat).await;
    assert_eq!(noted_done(&fx), 4);
    assert_eq!(events(&fx), (1, 1));
}

#[tokio::test]
async fn the_step_of_a_workflow_that_a_chat_started_raises_nothing_and_the_owner_does() {
    let (fx, worker) = setup(ANSWER).await;
    let file = fx.space_dir.join("workflows/ship.yaml");
    let task =
        r#"steps: [{ id: a, type: agent_turn, with: { agent: polvo, task: "move a\nwait" } }]"#;
    std::fs::write(file, task).unwrap();
    let call = WorkflowCall {
        space_id: &fx.space_id,
        caller: &"polvo".into(),
        thread_id: &fx.thread_id,
        name: "ship",
        input: &Value::Null,
    };
    (TURN_HOOKS.start_workflow)(&fx.turns, call).unwrap();
    wait_until(SOON, || noted_done(&fx) == 1).await;
    assert_eq!(events(&fx).0, 0);

    // While it works, a change that nobody is known for may be its own.
    let other = chat(&fx);
    send(&fx, &other, "slip b");
    ended(&fx, &other).await;
    assert_eq!(noted_done(&fx), 2);
    assert_eq!(events(&fx).0, 0);
    // One of another chat for certain is not, and the owner's never is.
    send(&fx, &other, "move c");
    ended(&fx, &other).await;
    assert_eq!(events(&fx).0, 1);
    owner_moves(&fx, "a", "todo").await;
    owner_moves(&fx, "a", "done").await;
    assert_eq!(events(&fx).0, 2);
    worker.go_on.notify_one();
}

#[tokio::test]
async fn a_restart_starts_the_run_of_a_change_once() {
    let (fx, _) = setup(ANSWER).await;
    // Saved, and no worker has looked at it yet.
    owner_moves(&fx, "a", "done").await;
    // Moved after the last look, so the start finds it.
    write_task(&fx.space_dir, "b", "done");

    let data_dir = &fx.services.data_dir;
    for _ in 0..2 {
        let storage = Storage::open(&data_dir.join("polvo.sqlite3")).unwrap();
        let done = note_tasks_of_space(&storage, &fx.space_id);
        save_tasks_done(&storage, &fx.space_id, &done);
        storage.mark_interrupted_on_startup().unwrap();
        let runtime = Arc::new(Worker::default());
        let turns = Turns::new(storage, runtime, TURN_HOOKS, data_dir.clone());
        let _engine = workflows::open(&turns, data_dir).unwrap();
        workflows::resume(&turns).await.unwrap();
        let worker = tokio::spawn(dispatch_events(turns.clone()));
        wait_until(SOON, || events(&fx) == (2, 2)).await;
        assert_eq!(started(&turns), ["a owner", "b agent"]);
        worker.abort();
    }
}

#[tokio::test]
async fn a_done_task_that_was_gone_and_is_back_raises_nothing() {
    let (fx, _) = setup(ANSWER).await;
    owner_moves(&fx, "a", "done").await;
    assert_eq!(events(&fx).0, 1);
    let (tasks, away) = (fx.space_dir.join("tasks"), fx.space_dir.join("away"));
    std::fs::rename(&tasks, &away).unwrap();
    note(&fx);
    std::fs::rename(&away, &tasks).unwrap();
    note(&fx);
    // Written down as done again, and that is all.
    assert_eq!(noted_done(&fx), 2);
    assert_eq!(events(&fx).0, 1);
    // One that moves after that counts, also one that was gone.
    owner_moves(&fx, "b", "done").await;
    assert_eq!(events(&fx).0, 2);
}

#[tokio::test]
async fn a_task_that_was_not_done_when_it_went_and_is_back_as_done_raises_its_event() {
    let (fx, _) = setup(ANSWER).await;
    // It was done once, and open again when it went.
    owner_moves(&fx, "a", "done").await;
    owner_moves(&fx, "a", "todo").await;
    assert_eq!(events(&fx).0, 1);
    std::fs::remove_dir_all(fx.space_dir.join("tasks/a")).unwrap();
    note(&fx);
    write_task(&fx.space_dir, "a", "done");
    note(&fx);
    assert_eq!(events(&fx).0, 2);
}

#[tokio::test]
async fn a_very_long_title_is_cut_and_loses_no_event() {
    let (fx, _) = setup(ANSWER).await;
    dispatch(&fx);
    // Three bytes each, so the cut falls inside one unless it looks for the boundary.
    let title = "語".repeat(40_000);
    let text = format!("---\nstatus: done\n---\n# {title}\n");
    std::fs::write(fx.space_dir.join("tasks/a/a.md"), text).unwrap();
    note(&fx);
    all_done(&fx, 1).await;
    let input = runs(&fx.turns)[0].input.clone();
    let cut = input["data"]["title"].as_str().unwrap();
    let start = cut.strip_suffix('…').unwrap();
    assert!(!start.is_empty() && title.starts_with(start), "{cut}");
    assert!(input["text"].as_str().unwrap().contains(cut));
}

#[tokio::test]
async fn the_first_look_at_a_space_raises_nothing() {
    let (fx, _) = setup(ANSWER).await;
    // As in a space from before Polvo wrote changes down.
    db(&fx)
        .execute_batch("DELETE FROM task_changes; UPDATE spaces SET task_changes_since = NULL")
        .unwrap();
    write_task(&fx.space_dir, "a", "done");
    note(&fx);
    assert_eq!(noted_done(&fx), 1);
    assert_eq!(events(&fx).0, 0);
    write_task(&fx.space_dir, "b", "done");
    note(&fx);
    assert_eq!(events(&fx).0, 1);
}

/// One by one, a push that finishes a thousand tasks keeps every other writer waiting.
#[tokio::test]
async fn the_events_of_one_call_are_saved_all_or_none_and_once() {
    let (fx, _) = setup(ANSWER).await;
    let task = |change_id, task_id: &str| DoneTask {
        change_id,
        task_id: task_id.into(),
        title: "A task".into(),
        actor: "owner".into(),
    };
    // The second one can never be an event, and takes none of the others with it.
    let done = [task(1, "a"), task(2, &"x".repeat(300)), task(3, "c")];
    let fail = "CREATE TRIGGER fail BEFORE INSERT ON received_events WHEN NEW.event_id = '3'
                BEGIN SELECT RAISE(ABORT, 'no'); END";
    db(&fx).execute_batch(fail).unwrap();
    assert!(!save_tasks_done(&fx.storage, &fx.space_id, &done));
    assert_eq!(events(&fx).0, 0);

    db(&fx).execute_batch("DROP TRIGGER fail").unwrap();
    assert!(save_tasks_done(&fx.storage, &fx.space_id, &done));
    assert_eq!(events(&fx).0, 2);
    assert!(!save_tasks_done(&fx.storage, &fx.space_id, &done));
    assert_eq!(events(&fx).0, 2);
}
