//! A task is a folder: `tasks/<id>/<id>.md`, its comments in `comments.jsonl` beside it, and any other
//! files that belong to it.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs::{File, FileType, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::{DateTime, SecondsFormat, Utc};
use serde_json::json;

use crate::spaces::fs::{SpaceFsError, resolve_confined_path};
use crate::spaces::schema::atomic_write;
use crate::types::{AgentId, TaskId, TaskStatus, TaskSummary};

const COMMENTS: &str = "comments.jsonl";

/// What a task file says. The page and the command in the agents' prompt read it the same way.
#[derive(Debug, PartialEq)]
pub struct Task {
    pub title: Option<String>,
    pub status: TaskStatus,
    pub unknown_status: Option<String>,
    pub order: Option<f64>,
    pub assignee: Option<String>,
}

pub fn read_task(text: &str) -> Task {
    let mut task = Task {
        title: None,
        status: TaskStatus::Todo,
        unknown_status: None,
        order: None,
        assignee: None,
    };
    let (yaml, body) = split_frontmatter(text);
    for line in yaml.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key.trim_end() == "assignee" {
            // All of it, because the page shows a name that it does not know as it is written.
            let name = value.split(" #").next().unwrap_or_default();
            let name = name.trim_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '\''));
            task.assignee = (!name.is_empty()).then(|| name.to_string());
            continue;
        }
        let value = value.split_whitespace().next().unwrap_or_default();
        let value = value.replace(['"', '\''], "").to_lowercase();
        match key.trim_end() {
            "status" if !value.is_empty() => {
                let known = TaskStatus::try_from(value.as_str());
                task.unknown_status = known.is_err().then_some(value);
                task.status = known.unwrap_or(TaskStatus::Todo);
            }
            "order" => task.order = value.parse().ok().filter(|order: &f64| order.is_finite()),
            _ => {}
        }
    }
    task.title = body
        .lines()
        .find_map(|line| line.strip_prefix("# "))
        .map(|title| title.trim().to_string())
        .filter(|title| !title.is_empty());
    task
}

/// The lines between the first `---` and the next one, and the text after them. An empty line after
/// the first `---` makes it a rule in the text.
pub(crate) fn split_frontmatter(text: &str) -> (&str, &str) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.split_inclusive('\n');
    let first = lines.next().unwrap_or_default();
    let mut end = first.len();
    let is_fence = |line: &str| line.trim_end_matches(['\r', '\n']) == "---";
    if !is_fence(first) {
        return ("", text);
    }
    for line in lines {
        if is_fence(line) {
            return (&text[first.len()..end], &text[end + line.len()..]);
        }
        if end == first.len() && line.trim_end().is_empty() {
            break;
        }
        end += line.len();
    }
    ("", text)
}

/// Doing, then todo, each by priority. Done tasks come last, the latest first.
pub fn list_tasks(space_root: &Path) -> Result<Vec<TaskSummary>, SpaceFsError> {
    let folders = match children(&space_root.join("tasks"), FileType::is_dir) {
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        folders => folders?,
    };
    let mut tasks = Vec::new();
    for (id, folder) in folders {
        // An agent can delete or replace a folder or a file at any time.
        let Ok(files) = children(&folder, FileType::is_file) else {
            continue;
        };
        let Some(path) = files.get(&format!("{id}.md")) else {
            continue;
        };
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let task = read_task(&String::from_utf8_lossy(&bytes));
        let comments = files.get(COMMENTS);
        let changed = modified(path).max(comments.and_then(|path| modified(path)));
        tasks.push(TaskSummary {
            id: id.as_str().into(),
            title: task.title.unwrap_or(id),
            status: task.status,
            unknown_status: task.unknown_status,
            order: task.order,
            assignee: task.assignee,
            updated_at: DateTime::<Utc>::from(changed.unwrap_or(SystemTime::UNIX_EPOCH))
                .to_rfc3339_opts(SecondsFormat::Millis, true),
            comments: comments.map_or(0, |path| count_lines(path)),
            chats: Vec::new(),
        });
    }
    tasks.sort_by(by_priority);
    Ok(tasks)
}

/// Gives the tasks of one agent to another. Returns the paths in the space that changed.
pub(super) fn reassign_tasks(
    space_root: &Path,
    from: &AgentId,
    to: &AgentId,
) -> std::io::Result<Vec<String>> {
    let mut changed = Vec::new();
    // A space may have no tasks.
    let folders = children(&space_root.join("tasks"), FileType::is_dir).unwrap_or_default();
    for (id, folder) in folders {
        let name = format!("{id}.md");
        let files = children(&folder, FileType::is_file).unwrap_or_default();
        let Some(path) = files.get(&name) else {
            continue;
        };
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        if read_task(&text).assignee.as_deref() != Some(from.as_str()) {
            continue;
        }
        let (yaml, _) = split_frontmatter(&text);
        let reassigned: String = yaml
            .split_inclusive('\n')
            .map(|line| match line.split_once(':') {
                Some((key, value)) if key.trim_end() == "assignee" => {
                    format!("{key}:{}", value.replacen(from.as_str(), to.as_str(), 1))
                }
                _ => line.to_string(),
            })
            .collect();
        atomic_write(path, text.replacen(yaml, &reassigned, 1).as_bytes())?;
        changed.push(format!("tasks/{id}/{name}"));
    }
    Ok(changed)
}

/// What is in a folder, by name, without what `*` in the agents' command leaves out too. A link is
/// neither a folder nor a file here, because it could lead out of the space.
fn children(
    folder: &Path,
    kind: fn(&FileType) -> bool,
) -> std::io::Result<HashMap<String, PathBuf>> {
    Ok(std::fs::read_dir(folder)?
        .flatten()
        .filter(|child| child.file_type().is_ok_and(|found| kind(&found)))
        .filter_map(|child| Some((child.file_name().into_string().ok()?, child.path())))
        .filter(|(name, _)| !name.starts_with('.'))
        .collect())
}

fn by_priority(a: &TaskSummary, b: &TaskSummary) -> Ordering {
    let place = |task: &TaskSummary| match task.status {
        TaskStatus::Doing => 0,
        TaskStatus::Todo => 1,
        TaskStatus::Done => 2,
    };
    let order = |task: &TaskSummary| task.order.unwrap_or(f64::INFINITY);
    let in_status = match a.status {
        TaskStatus::Done => b.updated_at.cmp(&a.updated_at),
        _ => order(a).total_cmp(&order(b)),
    };
    // By the path of the file, as `sort` in the agents' prompt does.
    let name = |task: &TaskSummary| format!("{}/", task.id);
    place(a)
        .cmp(&place(b))
        .then(in_status)
        .then_with(|| name(a).cmp(&name(b)))
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

fn count_lines(path: &Path) -> usize {
    let text = std::fs::read(path).unwrap_or_default();
    text.split(|byte| *byte == b'\n')
        .filter(|line| !line.trim_ascii().is_empty())
        .count()
}

/// Adds a comment of the owner. It never replaces the file, because an agent can append to it at the
/// same time. Returns the path of the comments in the space.
pub fn append_comment(
    space_root: &Path,
    id: &TaskId,
    text: &str,
    at: DateTime<Utc>,
) -> Result<String, SpaceFsError> {
    task_folder(space_root, id)?;
    let path = format!("{id}/{COMMENTS}");
    let (_tasks, path) = resolve_confined_path(space_root, &HashMap::new(), "tasks", &path)?;
    let mut file = OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(path)?;
    let at = at.to_rfc3339_opts(SecondsFormat::Secs, true);
    let comment = json!({ "by": "owner", "at": at, "text": text });
    let start = if ends_in_a_line(&mut file)? { "" } else { "\n" };
    file.write_all(format!("{start}{comment}\n").as_bytes())?;
    Ok(format!("tasks/{id}/{COMMENTS}"))
}

fn ends_in_a_line(file: &mut File) -> std::io::Result<bool> {
    if file.metadata()?.len() == 0 {
        return Ok(true);
    }
    let mut last = [0];
    file.seek(SeekFrom::End(-1))?;
    file.read_exact(&mut last)?;
    Ok(last == *b"\n")
}

/// Deletes the folder of the task with all that is in it, and returns its path in the space.
pub fn delete_task(space_root: &Path, id: &TaskId) -> Result<String, SpaceFsError> {
    std::fs::remove_dir_all(task_folder(space_root, id)?)?;
    Ok(format!("tasks/{id}"))
}

/// Where the uploads of the owner go. It may not be there yet.
pub fn uploads_folder(space_root: &Path, id: &TaskId) -> Result<PathBuf, SpaceFsError> {
    task_folder(space_root, id)?;
    let path = format!("{id}/files");
    Ok(resolve_confined_path(space_root, &HashMap::new(), "tasks", &path)?.1)
}

/// A file in the folder of a task. `path` starts at that folder.
pub fn file_of_task(space_root: &Path, id: &TaskId, path: &str) -> Result<PathBuf, SpaceFsError> {
    task_folder(space_root, id)?;
    let path = format!("{id}/{path}");
    let (_tasks, file) = resolve_confined_path(space_root, &HashMap::new(), "tasks", &path)?;
    if !file.is_file() {
        return Err(SpaceFsError::NotFound);
    }
    Ok(file)
}

/// The folder of a task that exists.
fn task_folder(space_root: &Path, id: &TaskId) -> Result<PathBuf, SpaceFsError> {
    if id.as_str().contains('/') {
        return Err(SpaceFsError::InvalidPath);
    }
    let (_tasks, folder) =
        resolve_confined_path(space_root, &HashMap::new(), "tasks", id.as_str())?;
    if !folder.join(format!("{id}.md")).is_file() {
        return Err(SpaceFsError::NotFound);
    }
    Ok(folder)
}
