mod support;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, SystemTime};

use http::StatusCode;
use polvo::runtime::TurnRequest;
use polvo::spaces::git::git_run;
use polvo::spaces::tasks::{list_tasks, read_task};
use polvo::types::{TaskStatus, TaskSummary};
use serde_json::{Value, json};
use support::Fixture;

fn write(fx: &Fixture, name: &str, text: &str) -> PathBuf {
    let path = fx.space_dir.join("tasks").join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    path
}

/// Writes `tasks/<id>/<id>.md`.
fn write_task(fx: &Fixture, id: &str, text: &str) -> PathBuf {
    write(fx, &format!("{id}/{id}.md"), text)
}

fn read(fx: &Fixture, name: &str) -> String {
    std::fs::read_to_string(fx.space_dir.join("tasks").join(name)).unwrap()
}

fn tasks(fx: &Fixture) -> Vec<TaskSummary> {
    list_tasks(&fx.space_dir).unwrap()
}

fn ids(tasks: &[TaskSummary]) -> Vec<&str> {
    tasks.iter().map(|task| task.id.as_str()).collect()
}

fn last_commit(fx: &Fixture) -> String {
    git_run(
        &fx.space_dir,
        &["show", "--pretty=%s", "--name-status", "HEAD"],
    )
    .unwrap()
}

async fn call(fx: &Fixture, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
    let uri = format!("/api/v1/spaces/{}/tasks{path}", fx.space_id);
    fx.http(method, &uri, body).await
}

async fn prompt(fx: &Fixture) -> String {
    let request = TurnRequest {
        space_id: fx.space_id.clone(),
        thread_id: fx.thread_id.clone(),
        agent_id: "polvo".into(),
        run_id: "run".into(),
        ..Default::default()
    };
    let turn = fx.live_runtime().prepare_turn(&request).await.unwrap();
    turn.system_prompt
}

/// Runs a command of the prompt in the tasks folder of the space. A command that waits for input
/// waits for ever, because the other end of its input stays open.
fn run(fx: &Fixture, command: &str) -> Output {
    let folder = fx.space_dir.join("tasks");
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(command.replace("/workspace/tasks", folder.to_str().unwrap()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let input = child.stdin.take();
    let started = SystemTime::now();
    while child.try_wait().unwrap().is_none() {
        assert!(
            started.elapsed().unwrap() < Duration::from_secs(20),
            "it waits for input"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(input);
    child.wait_with_output().unwrap()
}

/// The commands of the prompt's part about tasks: the one that lists them, and the one that comments.
async fn commands(fx: &Fixture) -> [String; 2] {
    let prompt = prompt(fx).await;
    let (_, part) = prompt.split_once("## Tasks").unwrap();
    let mut blocks = part
        .split("```sh\n")
        .skip(1)
        .map(|block| block.split_once("\n```").unwrap().0.to_string());
    [blocks.next().unwrap(), blocks.next().unwrap()]
}

#[test]
fn a_task_file_is_read_as_it_was_meant() {
    let read = |text: &str| {
        let task = read_task(text);
        (task.title.unwrap_or_default(), task.status, task.order)
    };
    let todo = |title: &str, order| (title.to_string(), TaskStatus::Todo, order);
    assert_eq!(read(""), todo("", None));
    assert_eq!(read("Only text\n"), todo("", None));
    assert_eq!(read("# Plain\n\nstatus: done\n"), todo("Plain", None));
    assert_eq!(
        read("---\n\n# After a rule\n---\n"),
        todo("After a rule", None)
    );
    assert_eq!(read("---\nstatus: done\n# No end\n"), todo("No end", None));
    assert_eq!(
        read("---  \nstatus: done\n---\n# Spaces\n"),
        todo("Spaces", None)
    );
    assert_eq!(read("---\norder: soon\n---\n# A\n"), todo("A", None));
    assert_eq!(read("---\norder: .inf\n---\n# A\n"), todo("A", None));
    assert_eq!(
        read("---\r\nstatus: \"Doing\" # now\r\norder: -1.5\r\n---\r\n# A title \r\nText\r\n"),
        ("A title".to_string(), TaskStatus::Doing, Some(-1.5))
    );
}

#[test]
fn only_an_unknown_status_is_reported() {
    let unknown = |text: &str| read_task(text).unknown_status;
    assert_eq!(
        unknown("---\nstatus: blocked\n---\n"),
        Some("blocked".into())
    );
    for fine in [
        "# A\n",
        "---\norder: 1\n---\n",
        "---\nstatus:\n---\n",
        "---\nstatus: 'DONE'\n---\n",
    ] {
        assert_eq!(unknown(fine), None, "{fine}");
    }
}

#[test]
fn the_assignee_is_read_as_it_is_written() {
    let who = |line: &str| read_task(&format!("---\n{line}\n---\n# A\n")).assignee;
    for (line, name) in [
        ("assignee: ada", "ada"),
        ("assignee : 'owner' # me\r", "owner"),
        ("assignee: \"Ana Maria\"", "Ana Maria"),
        ("assignee: ada\nassignee: nova", "nova"),
        ("assignee: O'Brien", "O'Brien"),
        ("assignee: \"O'Brien\" # them", "O'Brien"),
    ] {
        assert_eq!(who(line).as_deref(), Some(name), "{line}");
    }
    for nobody in [
        "status: todo",
        "assignee:",
        "assignee: # ada",
        "assignee: ''",
        "assignees: ada",
    ] {
        assert_eq!(who(nobody), None, "{nobody}");
    }
    assert_eq!(read_task("# A\n\nassignee: ada\n").assignee, None);
}

#[test]
fn done_tasks_are_last_with_the_latest_first() {
    let fx = Fixture::new(0);
    assert_eq!(tasks(&fx), []);
    let day = |n: u64| SystemTime::UNIX_EPOCH + Duration::from_secs(n * 86_400);
    for (id, changed) in [("old", 1), ("new", 3), ("talked", 1)] {
        let path = write_task(&fx, id, "---\nstatus: done\norder: 1\n---\n");
        std::fs::File::open(path)
            .unwrap()
            .set_modified(day(changed))
            .unwrap();
    }
    let comments = write(&fx, "talked/comments.jsonl", "{}\nnot json\n\n");
    std::fs::File::open(comments)
        .unwrap()
        .set_modified(day(5))
        .unwrap();
    write_task(&fx, "open", "");

    let tasks = tasks(&fx);
    assert_eq!(ids(&tasks), ["open", "talked", "new", "old"]);
    assert_eq!(tasks[1].comments, 2);
    assert_eq!(tasks[1].updated_at, "1970-01-06T00:00:00.000Z");
    assert_eq!(tasks[1].title, "talked");
}

#[tokio::test]
async fn the_command_of_the_prompt_lists_open_tasks_in_the_order_of_the_page() {
    let fx = Fixture::new(0);
    let [list, _] = commands(&fx).await;
    assert!(fx.space_dir.join("tasks").is_dir());
    assert_eq!(run(&fx, &list).stdout, b"");
    assert_eq!(tasks(&fx), []);

    for (name, text) in [
        ("plain", "# No frontmatter\n\nstatus: done\norder: 1\n"),
        ("no-order", "---\nstatus: todo\n---\n# No order\n"),
        (
            "negative",
            "---\norder: -20.5\nstatus: todo\n---\n# Negative\n",
        ),
        ("half", "---\nstatus: todo\norder: 1.5\n---\n# Half\n"),
        ("one", "---\nstatus: todo\norder: 1\n---\n# One\n"),
        ("ten", "---\nstatus: todo\norder: 10\n---\n# Ten\n"),
        ("ten-too", "---\nstatus: todo\norder: 10\n---\n# Ten too\n"),
        (
            "windows",
            "---\r\nstatus: doing\r\norder: 2\r\n---\r\n# Windows\r\n\r\nText\r\n",
        ),
        (
            "quoted",
            "---\nstatus: \"Doing\"\norder: '1'\n---\n# Quoted\n",
        ),
        (
            "rule",
            "---\nstatus: doing\norder: 3\n---\n# Rule\n\n---\nstatus: done\norder: 0\n---\n# No\n",
        ),
        (
            "text",
            "---\nstatus: todo\norder: 5\n---\n# Text\n\nstatus: done\norder: 0\n",
        ),
        ("odd", "---\nstatus: blocked\norder: 6\n---\n# Odd status\n"),
        (
            "bad-order",
            "---\nstatus: todo\norder: soon\n---\n# Bad order\n",
        ),
        ("letters", "---\norder: 12abc\n---\n# Letters\n"),
        ("comma", "---\norder: 1,5\n---\n# Comma\n"),
        ("hex", "---\norder: 0x10\n---\n# Hex\n"),
        ("power", "---\norder: 1e999x\n---\n# Power\n"),
        ("not-closed", "---\nstatus: doing\norder: 1\n# Not closed\n"),
        ("spaces", "---\nstatus: doing\norder: 1\n--- \n# Spaces\n"),
        ("blank", "---\n\nstatus: doing\n---\n# Blank\n"),
        ("no-title", "---\nstatus: todo\norder: 7\n---\nOnly text\n"),
        ("mine", "---\nassignee: polvo\norder: 9\n---\n# Mine\n"),
        (
            "yours",
            "---\r\nassignee : \"owner\" # you\r\norder: 9\r\n---\r\n# Yours\r\n",
        ),
        (
            "theirs",
            "---\norder: 9\nassignee: Ana Maria\n---\n# Theirs\n",
        ),
        (
            "nobody",
            "---\nassignee: # ada\norder: 9\n---\n# Nobody\n\nassignee: ada\n",
        ),
        (
            "quote",
            "---\nassignee: 'O'Brien' # them\norder: 9\n---\n# Quote\n",
        ),
        ("not-closed-too", "---\nassignee: ada\n# Not closed\n"),
        ("finished", "---\nstatus: done\norder: 0\n---\n# Finished\n"),
        ("Two Words", "---\nstatus: todo\norder: 8\n---\n# Two\n"),
    ] {
        write_task(&fx, name, text);
    }
    write_task(&fx, "one-more", "---\norder: 1\n---\n# After one\n");
    write_task(&fx, "empty", "");
    for no_task in [
        "one/research.md",
        "no-task/notes.md",
        "loose.md",
        "one/two/two.md",
        ".hidden/.hidden.md",
        "Case/case.md",
    ] {
        write(&fx, no_task, "# No task\n");
    }
    write(&fx, "one/comments.jsonl", "{}\n");

    let listed = run(&fx, &list);
    assert_eq!(String::from_utf8_lossy(&listed.stderr), "");
    let listed = String::from_utf8(listed.stdout).unwrap();
    let folder = fx.space_dir.join("tasks");
    let page: String = tasks(&fx)
        .iter()
        .filter(|task| task.status != TaskStatus::Done)
        .map(|task| {
            let file = folder.join(format!("{0}/{0}.md", task.id));
            let title = match task.id.as_str() {
                "no-title" | "empty" => "",
                _ => &task.title,
            };
            let order = task.order.unwrap_or(f64::INFINITY);
            format!(
                "{}\t{order}\t{}\t{}\t{title}\n",
                task.status.as_str(),
                file.display(),
                task.assignee.as_deref().unwrap_or("-")
            )
        })
        .collect();
    assert_eq!(listed, page);
    assert_eq!(listed.lines().count(), 30);
    assert!(listed.starts_with("doing\t1\t"), "{listed}");
}

#[tokio::test]
async fn the_command_of_the_prompt_adds_a_comment_byte_for_byte() {
    let fx = Fixture::new(0);
    let [_, comment] = commands(&fx).await;
    if Command::new("jq").arg("--version").output().is_err() {
        eprintln!("skipped: this machine has no jq, which the sandbox has");
        return;
    }
    write_task(&fx, "menu", "# Menu\n");
    let text = "It's \"done\" $(touch ran) `touch ran` $HOME \\n\nEOF\n```js\n{\"by\":\"owner\"}\n```\n---";
    let comment = comment.replace("<name>", "menu").replace("your text", text);
    for _ in 0..2 {
        let done = run(&fx, &comment);
        assert!(
            done.status.success(),
            "{}",
            String::from_utf8_lossy(&done.stderr)
        );
    }

    let stored = read(&fx, "menu/comments.jsonl");
    let lines: Vec<Value> = stored
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[1]["by"], "polvo");
    assert_eq!(lines[1]["text"].as_str().unwrap().trim_end(), text);
    let at = lines[1]["at"].as_str().unwrap();
    assert!(chrono::DateTime::parse_from_rfc3339(at).is_ok(), "{at}");
    assert_eq!(tasks(&fx)[0].comments, 2);
}

#[tokio::test]
async fn an_agent_gets_the_folder_of_the_tasks() {
    let fx = Fixture::new(0);
    let prompt = prompt(&fx).await;
    assert!(
        prompt.contains("/workspace/wiki, /workspace/tasks"),
        "{prompt}"
    );
    assert!(!prompt.contains("{{"));
    assert!(prompt.contains("assigned to you (`polvo`)"), "{prompt}");
    assert!(fx.space_dir.join("tasks").is_dir());
}

#[tokio::test]
async fn a_comment_is_added_to_what_is_there_and_committed_alone() {
    let fx = Fixture::new(0);
    write_task(&fx, "menu", "# Menu\n");
    write(&fx, "menu/comments.jsonl", "cut off by an agent");
    let send = |text: &str| Some(json!({ "text": text }));

    let (status, body) = call(&fx, "POST", "/menu/comments", send(" Now?\n\"Yes\"\n")).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    call(&fx, "POST", "/menu/comments", send("Two")).await;

    let stored = read(&fx, "menu/comments.jsonl");
    let lines: Vec<_> = stored.lines().collect();
    assert_eq!(lines.len(), 3, "{stored}");
    assert_eq!(lines[0], "cut off by an agent");
    let comment: Value = serde_json::from_str(lines[1]).unwrap();
    assert_eq!(comment["by"], "owner");
    assert_eq!(comment["text"], "Now?\n\"Yes\"");
    assert!(stored.ends_with('\n'));
    assert_eq!(
        last_commit(&fx),
        "[user] Comment on tasks/menu\n\nM\ttasks/menu/comments.jsonl\n"
    );

    let (_, list) = call(&fx, "GET", "", None).await;
    assert_eq!(list["tasks"][0]["comments"], 3);
    assert_eq!(list["tasks"][0]["status"], "todo");
    let refused = [("/menu/comments", " \n"), ("/gone/comments", "Hi")];
    for ((path, text), code) in refused.into_iter().zip(["empty_comment", "not_found"]) {
        let (_, body) = call(&fx, "POST", path, send(text)).await;
        assert_eq!(body["error"]["code"], code);
    }
    assert!(!fx.space_dir.join("tasks/gone").exists());
}

#[tokio::test]
async fn deleting_a_task_takes_what_belongs_to_it_and_nothing_else() {
    let fx = Fixture::new(0);
    for name in [
        "menu/menu.md",
        "menu/comments.jsonl",
        "menu/files/a.txt",
        "menu/research.md",
        "menu-2/menu-2.md",
    ] {
        write(&fx, name, "x\n");
    }
    git_run(&fx.space_dir, &["add", "tasks"]).unwrap();
    let who = ["-c", "user.name=a", "-c", "user.email=a@a"];
    git_run(
        &fx.space_dir,
        &[&who[..], &["commit", "-m", "tasks"]].concat(),
    )
    .unwrap();

    let (status, body) = call(&fx, "DELETE", "/menu", None).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_eq!(ids(&tasks(&fx)), ["menu-2"]);
    assert!(!fx.space_dir.join("tasks/menu").exists());
    assert_eq!(
        last_commit(&fx),
        "[user] Delete tasks/menu\n\nD\ttasks/menu/comments.jsonl\nD\ttasks/menu/files/a.txt\nD\ttasks/menu/menu.md\nD\ttasks/menu/research.md\n"
    );
    // A folder without a task is not deleted.
    write(&fx, "notes/research.md", "x\n");
    let (status, _) = call(&fx, "DELETE", "/notes", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(read(&fx, "notes/research.md"), "x\n");
    // Never committed, and without comments.
    write_task(&fx, "new", "x\n");
    assert_eq!(
        call(&fx, "DELETE", "/new", None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&fx, "DELETE", "/new", None).await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn a_task_cannot_reach_out_of_its_folder() {
    let fx = Fixture::new(0);
    let secret = fx.tmp.path().join("secret");
    std::fs::write(&secret, "# Secret\n").unwrap();
    write_task(&fx, "menu", "# Menu\n");
    let outside = fx.tmp.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("outside.md"), "# Outside\n").unwrap();
    std::fs::create_dir(fx.space_dir.join("tasks/leak")).unwrap();
    for (target, name) in [
        (&secret, "leak/leak.md"),
        (&secret, "menu/comments.jsonl"),
        (&outside, "outside"),
    ] {
        std::os::unix::fs::symlink(target, fx.space_dir.join("tasks").join(name)).unwrap();
    }
    assert_eq!(ids(&tasks(&fx)), ["menu"]);
    assert_eq!(tasks(&fx)[0].comments, 0);

    let text = Some(json!({ "text": "Hi" }));
    let (status, _) = call(&fx, "POST", "/menu/comments", text.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(&fx, "DELETE", "/outside", None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(outside.join("outside.md").exists());
    for path in ["/..%2Fspace", "/menu%2F..", "/%2E%2E"] {
        let (status, _) = call(&fx, "DELETE", path, None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path}");
    }
    assert_eq!(std::fs::read_to_string(&secret).unwrap(), "# Secret\n");
    assert!(Path::new(&fx.space_dir.join("space.yaml")).exists());
}

#[tokio::test]
async fn the_files_routes_edit_tasks_and_commit_them() {
    let fx = Fixture::new(0);
    let uri = format!("/api/v1/spaces/{}/file", fx.space_id);
    let file = json!({ "root": "tasks", "path": "menu/menu.md", "text": "# Menu\n" });
    let (status, body) = fx.http("POST", &uri, Some(file)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        last_commit(&fx),
        "[user] Create tasks/menu/menu.md\n\nA\ttasks/menu/menu.md\n"
    );
    let files = format!("/api/v1/spaces/{}/files", fx.space_id);
    let (_, list) = fx.http("GET", &files, None).await;
    let listed = list["entries"].as_array().unwrap();
    assert!(
        listed
            .iter()
            .any(|file| file["full_path"] == "tasks/menu/menu.md")
    );
}

#[tokio::test]
async fn a_new_task_never_joins_a_folder_that_is_there() {
    let fx = Fixture::new(0);
    let uri = format!("/api/v1/spaces/{}/file", fx.space_id);
    let create = |path: &str| {
        let file = json!({ "root": "tasks", "path": path, "text": "# Menu\n" });
        fx.http("POST", &uri, Some(file))
    };
    write(&fx, "menu/comments.jsonl", "{}\n");
    std::fs::create_dir(fx.space_dir.join("tasks/empty")).unwrap();
    for path in ["menu/menu.md", "empty/empty.md"] {
        let (status, body) = create(path).await;
        assert_eq!(status, StatusCode::CONFLICT, "{path}");
        assert_eq!(body["error"]["code"], "already_exists");
        assert!(!fx.space_dir.join("tasks").join(path).exists());
    }
    // Another file in the folder of a task is no new task.
    let (status, body) = create("menu/notes.md").await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

fn files_uri(fx: &Fixture, id: &str) -> String {
    format!("/api/v1/spaces/{}/tasks/{id}/files", fx.space_id)
}

#[tokio::test]
async fn an_uploaded_file_lands_in_the_folder_of_the_task_and_is_committed() {
    let fx = Fixture::new(0);
    write_task(&fx, "menu", "# Menu\n");
    let uri = files_uri(&fx, "menu");

    let (status, first) = fx
        .upload(&format!("{uri}?name=My%20caf%C3%A9.png"), b"one".to_vec())
        .await;
    assert_eq!(status, StatusCode::OK, "{first}");
    assert_eq!(first["name"], "My-café.png");
    assert_eq!(first["path"], "/workspace/tasks/menu/files/My-café.png");
    let (_, second) = fx
        .upload(&format!("{uri}?name=My%20caf%C3%A9.png"), b"two".to_vec())
        .await;
    assert_eq!(second["name"], "My-café-2.png");
    assert_eq!(read(&fx, "menu/files/My-café.png"), "one");
    assert_eq!(read(&fx, "menu/files/My-café-2.png"), "two");
    let log = git_run(
        &fx.space_dir,
        &[
            "-c",
            "core.quotePath=false",
            "log",
            "-2",
            "--pretty=%s",
            "--name-status",
        ],
    )
    .unwrap();
    assert_eq!(
        log,
        "[user] Add tasks/menu/files/My-café-2.png\n\nA\ttasks/menu/files/My-café-2.png\n\
         [user] Add tasks/menu/files/My-café.png\n\nA\ttasks/menu/files/My-café.png\n"
    );

    // A name never leads out of the folder.
    let (_, moved) = fx
        .upload(&format!("{uri}?name=..%2F..%2Fspace.yaml"), b"x".to_vec())
        .await;
    assert_eq!(moved["path"], "/workspace/tasks/menu/files/space.yaml");

    let (status, _) = call(&fx, "DELETE", "/menu", None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(!fx.space_dir.join("tasks/menu").exists());
}

#[tokio::test]
async fn an_upload_that_is_too_large_or_has_no_task_leaves_nothing() {
    let fx = Fixture::new(0);
    write_task(&fx, "menu", "# Menu\n");
    let uri = files_uri(&fx, "menu");
    let folder = fx.space_dir.join("tasks/menu/files");

    let largest = vec![0; 25 << 20];
    let (status, _) = fx.upload(&format!("{uri}?name=a.bin"), largest).await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = fx
        .upload(&format!("{uri}?name=b.bin"), vec![0; (25 << 20) + 1])
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(body["error"]["message"], "b.bin is larger than 25 MB");
    let left: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|file| file.unwrap().file_name())
        .collect();
    assert_eq!(left, ["a.bin"]);

    let (status, _) = fx.upload(&format!("{uri}?name=.."), vec![1]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let gone = files_uri(&fx, "gone");
    let (status, _) = fx.upload(&format!("{gone}?name=a.txt"), vec![1]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(!fx.space_dir.join("tasks/gone").exists());

    // An agent can put a link where the uploads go.
    std::fs::remove_dir_all(&folder).unwrap();
    std::os::unix::fs::symlink(fx.space_dir.join("wiki"), &folder).unwrap();
    let (status, _) = fx.upload(&format!("{uri}?name=a.txt"), vec![1]).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn the_page_gets_the_pictures_of_a_task_and_nothing_else() {
    let fx = Fixture::new(0);
    write_task(&fx, "menu", "# Menu\n");
    write_task(&fx, "other", "# Other\n");
    for name in [
        "menu/files/after.PNG",
        "menu/my chart.png",
        "menu/files/page.html",
        "menu/files/logo.svg",
        "other/secret.png",
    ] {
        write(&fx, name, "<script>");
    }
    std::os::unix::fs::symlink(
        fx.space_dir.join("space.yaml"),
        fx.space_dir.join("tasks/menu/link.png"),
    )
    .unwrap();
    let get = async |path: &str| {
        let uri = format!("/api/v1/spaces/{}/tasks/menu/pictures/{path}", fx.space_id);
        fx.send("GET", &uri, "", axum::body::Body::empty()).await
    };

    for path in ["files/after.PNG", "my%20chart.png"] {
        let response = get(path).await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        let headers = response.headers();
        assert_eq!(headers["content-type"], "image/png");
        assert_eq!(headers["x-content-type-options"], "nosniff");
        assert_eq!(headers["content-security-policy"], "sandbox");
        // An agent can write a better one to the same name.
        assert_eq!(headers["cache-control"], "private, no-cache");
    }
    for (path, status) in [
        ("files/page.html", StatusCode::NOT_FOUND),
        ("files/logo.svg", StatusCode::NOT_FOUND),
        ("menu.md", StatusCode::NOT_FOUND),
        ("files", StatusCode::NOT_FOUND),
        ("gone.png", StatusCode::NOT_FOUND),
        ("link.png", StatusCode::FORBIDDEN),
        ("..%2Fother%2Fsecret.png", StatusCode::BAD_REQUEST),
    ] {
        assert_eq!(get(path).await.status(), status, "{path}");
    }
}

#[tokio::test]
async fn the_page_gets_the_pictures_in_an_agents_folder_and_nothing_else() {
    let fx = Fixture::new(0);
    let agents = fx.space_dir.join("agents/polvo/deliverables");
    std::fs::create_dir_all(&agents).unwrap();
    for name in ["after.PNG", "my chart.png", "page.html", "logo.svg"] {
        std::fs::write(agents.join(name), "<script>").unwrap();
    }
    std::fs::write(fx.space_dir.join("secret.png"), "secret").unwrap();
    std::os::unix::fs::symlink(fx.space_dir.join("secret.png"), agents.join("link.png")).unwrap();
    let get = async |path: &str| {
        let uri = format!("/api/v1/spaces/{}/agent-pictures/{path}", fx.space_id);
        fx.send("GET", &uri, "", axum::body::Body::empty()).await
    };

    for name in ["after.PNG", "my%20chart.png"] {
        let response = get(&format!("polvo/deliverables/{name}")).await;
        assert_eq!(response.status(), StatusCode::OK, "{name}");
        let headers = response.headers();
        assert_eq!(headers["content-type"], "image/png");
        assert_eq!(headers["x-content-type-options"], "nosniff");
        assert_eq!(headers["content-security-policy"], "sandbox");
        assert_eq!(headers["cache-control"], "private, no-cache");
    }
    for (path, status) in [
        ("polvo/deliverables/page.html", StatusCode::NOT_FOUND),
        ("polvo/deliverables/logo.svg", StatusCode::NOT_FOUND),
        ("polvo/deliverables/gone.png", StatusCode::NOT_FOUND),
        ("polvo/deliverables/link.png", StatusCode::FORBIDDEN),
        ("..%2Fsecret.png", StatusCode::BAD_REQUEST),
    ] {
        assert_eq!(get(path).await.status(), status, "{path}");
    }
}
