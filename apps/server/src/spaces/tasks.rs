//! Tasks are files: `tasks/<id>.md`, with its comments in `<id>.comments.jsonl` beside it.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::{DateTime, SecondsFormat, Utc};
use serde_json::json;

use crate::spaces::fs::{SpaceFsError, resolve_confined_path};
use crate::types::{TaskId, TaskStatus, TaskSummary};

const COMMENTS: &str = ".comments.jsonl";

/// What a task file says. The page and the command in the agents' prompt read it the same way.
#[derive(Debug, PartialEq)]
pub struct Task {
    pub title: Option<String>,
    pub status: TaskStatus,
    pub unknown_status: Option<String>,
    pub order: Option<f64>,
}

pub fn read_task(text: &str) -> Task {
    let mut task = Task {
        title: None,
        status: TaskStatus::Todo,
        unknown_status: None,
        order: None,
    };
    let (yaml, body) = split_frontmatter(text);
    for line in yaml.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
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
fn split_frontmatter(text: &str) -> (&str, &str) {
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
    let children = match std::fs::read_dir(space_root.join("tasks")) {
        Ok(children) => children,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err.into()),
    };
    // A link could lead out of the space, so only real files count.
    let files: HashMap<String, PathBuf> = children
        .flatten()
        .filter(|child| child.file_type().is_ok_and(|kind| kind.is_file()))
        .filter_map(|child| Some((child.file_name().into_string().ok()?, child.path())))
        .collect();

    let mut tasks = Vec::new();
    for (name, path) in &files {
        let Some(id) = name.strip_suffix(".md") else {
            continue;
        };
        // An agent can delete or replace a file at any time.
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let task = read_task(&String::from_utf8_lossy(&bytes));
        let comments = files.get(&format!("{id}{COMMENTS}"));
        let changed = modified(path).max(comments.and_then(|path| modified(path)));
        tasks.push(TaskSummary {
            id: id.into(),
            title: task.title.unwrap_or_else(|| id.to_string()),
            status: task.status,
            unknown_status: task.unknown_status,
            order: task.order,
            updated_at: DateTime::<Utc>::from(changed.unwrap_or(SystemTime::UNIX_EPOCH))
                .to_rfc3339_opts(SecondsFormat::Millis, true),
            comments: comments.map_or(0, |path| count_lines(path)),
        });
    }
    tasks.sort_by(by_priority);
    Ok(tasks)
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
    // By the name of the file, as `sort` in the agents' prompt does.
    let name = |task: &TaskSummary| format!("{}.md", task.id);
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
    if !task_path(space_root, id, ".md")?.is_file() {
        return Err(SpaceFsError::NotFound);
    }
    let path = task_path(space_root, id, COMMENTS)?;
    let mut file = OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(path)?;
    let at = at.to_rfc3339_opts(SecondsFormat::Secs, true);
    let comment = json!({ "by": "owner", "at": at, "text": text });
    let start = if ends_in_a_line(&mut file)? { "" } else { "\n" };
    file.write_all(format!("{start}{comment}\n").as_bytes())?;
    Ok(format!("tasks/{id}{COMMENTS}"))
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

/// Deletes the task with all that belongs to it, and returns the deleted paths in the space.
pub fn delete_task(space_root: &Path, id: &TaskId) -> Result<Vec<String>, SpaceFsError> {
    if !task_path(space_root, id, ".md")?.is_file() {
        return Err(SpaceFsError::NotFound);
    }
    let mut deleted = Vec::new();
    // The task goes last: if this fails, the owner still sees it and can try again.
    for suffix in [".files", COMMENTS, ".md"] {
        let path = task_path(space_root, id, suffix)?;
        if path.is_dir() {
            std::fs::remove_dir_all(path)?;
        } else if path.exists() {
            std::fs::remove_file(path)?;
        } else {
            continue;
        }
        deleted.push(format!("tasks/{id}{suffix}"));
    }
    Ok(deleted)
}

fn task_path(space_root: &Path, id: &TaskId, suffix: &str) -> Result<PathBuf, SpaceFsError> {
    if id.as_str().is_empty() || id.as_str().contains('/') {
        return Err(SpaceFsError::InvalidPath);
    }
    let name = format!("{id}{suffix}");
    let (_tasks, path) = resolve_confined_path(space_root, &HashMap::new(), "tasks", &name)?;
    Ok(path)
}
