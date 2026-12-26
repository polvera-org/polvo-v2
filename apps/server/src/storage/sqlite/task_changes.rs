use std::collections::{BTreeMap, BTreeSet, HashMap};

use anyhow::Result;
use rusqlite::{Connection, params};
use serde_json::Value;

use super::delegations::starts_no_event;
use super::{Storage, now_rfc3339};
use crate::storage::DoneTask;
use crate::types::{
    AgentId, EventEnvelope, NotedTaskStatus, RunId, SpaceId, TaskChat, TaskId, TaskSummary,
    ThreadId,
};

struct ActiveRun {
    id: RunId,
    thread_id: ThreadId,
    agent_id: AgentId,
    /// What its tool calls were given.
    inputs: Vec<Value>,
    /// See [`starts_no_event`].
    starts_no_event: bool,
}

impl Storage {
    /// Adds a row for each task whose status is not the one of its last row. The first call for a
    /// space writes down where its tasks stand, as nobody's change.
    ///
    /// A change belongs to a run if that run is active and is the only active one that named the
    /// task in a tool call. In any other case the row says that it was an agent, and not which.
    ///
    /// Returns the tasks that moved to done, without those that a workflow's turn moved, or may
    /// have moved: a workflow that such a change starts could start itself again and again. Without
    /// those too that were done when they went and are back: a restored folder is old work.
    pub fn record_task_changes(
        &self,
        space_id: &SpaceId,
        tasks: &[TaskSummary],
        by_owner: &BTreeSet<TaskId>,
    ) -> Result<Vec<DoneTask>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.unchecked_transaction()?;
        let now = now_rfc3339();
        let is_first = tx.execute(
            "UPDATE spaces SET task_changes_since = ?1 WHERE id = ?2 AND task_changes_since IS NULL",
            params![now, space_id],
        )? == 1;

        let mut last = last_statuses(&tx, space_id)?;
        let mut changes = Vec::new();
        for task in tasks {
            let status = NotedTaskStatus::from(task.status);
            let before = last.remove(&task.id).map(|(_, status)| status);
            if before != Some(status) {
                let is_restored = before == Some(NotedTaskStatus::Deleted)
                    && status == NotedTaskStatus::Done
                    && was_done_when_deleted(&tx, space_id, &task.id)?;
                changes.push((task.id.clone(), task.title.clone(), status, is_restored));
            }
        }
        for (id, (title, status)) in last {
            if status != NotedTaskStatus::Deleted {
                changes.push((id, title, NotedTaskStatus::Deleted, false));
            }
        }

        let any_changed = !changes.is_empty();
        let is_owners = |id: &TaskId| by_owner.contains(id);
        let runs = if is_first || changes.iter().all(|(id, ..)| is_owners(id)) {
            Vec::new()
        } else {
            active_runs(&tx, space_id)?
        };
        let mut done = Vec::new();
        for (id, title, status, is_restored) in changes {
            let mut naming = runs
                .iter()
                .filter(|run| run.inputs.iter().any(|input| names_task(input, &id)));
            let run = match (naming.next(), naming.next()) {
                (Some(run), None) if !is_owners(&id) => Some(run),
                _ => None,
            };
            let actor = match run {
                Some(run) => run.agent_id.as_str(),
                None if is_owners(&id) => "owner",
                None => "agent",
            };
            let may_start_work = match run {
                Some(run) => !run.starts_no_event,
                None => is_owners(&id) || !runs.iter().any(|run| run.starts_no_event),
            };
            tx.execute(
                "INSERT INTO task_changes
                     (space_id, task_id, title, status, actor, run_id, thread_id, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    space_id,
                    id,
                    title,
                    status,
                    actor,
                    run.map(|run| &run.id),
                    run.map(|run| &run.thread_id),
                    now
                ],
            )?;
            if status == NotedTaskStatus::Done && may_start_work && !is_first && !is_restored {
                done.push(DoneTask {
                    change_id: tx.last_insert_rowid(),
                    task_id: id,
                    title,
                    actor: actor.to_string(),
                });
            }
        }
        tx.commit()?;
        if any_changed {
            // `files.changed` can come before these rows.
            self.event_streams
                .publish(EventEnvelope::change(space_id, "tasks.changed"));
        }
        Ok(done)
    }

    /// The chats that changed the status of each task, the latest first. Those of an earlier task with
    /// the same name are left out.
    pub fn chats_of_tasks(&self, space_id: &SpaceId) -> Result<HashMap<TaskId, Vec<TaskChat>>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT changes.task_id, changes.thread_id, changes.actor, threads.title,
                    MAX(changes.created_at) AS at
             FROM task_changes AS changes LEFT JOIN threads ON threads.id = changes.thread_id
             WHERE changes.space_id = ?1 AND changes.thread_id IS NOT NULL
               AND NOT EXISTS (SELECT 1 FROM task_changes AS later
                               WHERE later.space_id = ?1 AND later.task_id = changes.task_id
                                 AND later.status = 'deleted' AND later.id > changes.id)
             GROUP BY changes.task_id, changes.thread_id ORDER BY at DESC, MAX(changes.id) DESC",
        )?;
        let rows = stmt.query_map(params![space_id], |row| {
            Ok((
                row.get::<_, TaskId>(0)?,
                TaskChat {
                    thread_id: row.get(1)?,
                    agent_id: row.get(2)?,
                    title: row.get(3)?,
                    at: row.get(4)?,
                },
            ))
        })?;
        let mut chats: HashMap<TaskId, Vec<TaskChat>> = HashMap::new();
        for row in rows {
            let (task_id, chat) = row?;
            chats.entry(task_id).or_default().push(chat);
        }
        Ok(chats)
    }
}

/// The title and the status in the last row of each task.
fn last_statuses(
    conn: &Connection,
    space_id: &SpaceId,
) -> Result<BTreeMap<TaskId, (String, NotedTaskStatus)>> {
    let mut stmt = conn.prepare(
        "SELECT task_id, title, status FROM task_changes WHERE id IN
             (SELECT MAX(id) FROM task_changes WHERE space_id = ?1 GROUP BY task_id)",
    )?;
    let rows = stmt.query_map(params![space_id], |row| {
        Ok((row.get(0)?, (row.get(1)?, row.get(2)?)))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Whether the task was done in its last row before it was deleted.
fn was_done_when_deleted(conn: &Connection, space_id: &SpaceId, id: &TaskId) -> Result<bool> {
    let status: NotedTaskStatus = conn.query_row(
        "SELECT status FROM task_changes
         WHERE space_id = ?1 AND task_id = ?2 AND status != 'deleted' ORDER BY id DESC LIMIT 1",
        params![space_id, id],
        |row| row.get(0),
    )?;
    Ok(status == NotedTaskStatus::Done)
}

/// The runs that have not ended, with their tool calls.
fn active_runs(conn: &Connection, space_id: &SpaceId) -> Result<Vec<ActiveRun>> {
    let mut runs = conn
        .prepare(
            "SELECT id, thread_id, agent_id FROM runs
             WHERE space_id = ?1 AND status IN ('queued', 'running')",
        )?
        .query_map(params![space_id], |row| {
            Ok(ActiveRun {
                id: row.get(0)?,
                thread_id: row.get(1)?,
                agent_id: row.get::<_, AgentId>(2)?.without_space(space_id),
                inputs: Vec::new(),
                starts_no_event: false,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if runs.is_empty() {
        return Ok(runs);
    }
    for run in &mut runs {
        run.starts_no_event = starts_no_event(conn, space_id, &run.thread_id, &run.id)?;
    }
    let mut stmt = conn.prepare(
        "SELECT run_id, data_json FROM events WHERE kind = 'tool.started' AND run_id IN
             (SELECT id FROM runs WHERE space_id = ?1 AND status IN ('queued', 'running'))",
    )?;
    let calls = stmt.query_map(params![space_id], |row| {
        Ok((row.get::<_, RunId>(0)?, row.get::<_, String>(1)?))
    })?;
    for call in calls {
        let (run_id, data) = call?;
        let mut data: Value = serde_json::from_str(&data).unwrap_or_default();
        if let Some(run) = runs.iter_mut().find(|run| run.id == run_id) {
            run.inputs.push(data["input"].take());
        }
    }
    Ok(runs)
}

/// Whether a text of a tool call holds the path of the task: `tasks/<id>` or `<id>/<id>.md`.
fn names_task(input: &Value, id: &TaskId) -> bool {
    match input {
        Value::String(text) => {
            holds_path(text, &format!("tasks/{id}")) || holds_path(text, &format!("{id}/{id}.md"))
        }
        Value::Array(items) => items.iter().any(|item| names_task(item, id)),
        Value::Object(fields) => fields.values().any(|field| names_task(field, id)),
        _ => false,
    }
}

/// Whether `path` is in the text and is not a part of longer names. `…` is beside what was left out
/// of a long text.
fn holds_path(text: &str, path: &str) -> bool {
    let in_name = |c: char| c.is_alphanumeric() || "-_.…\\".contains(c);
    text.match_indices(path).any(|(start, _)| {
        !text[..start].ends_with(in_name) && !text[start + path.len()..].starts_with(in_name)
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_tool_call_names_a_task_by_its_whole_path() {
        let id = "fix-login".into();
        for input in [
            json!({ "command": "sed -i 's/^status:.*/status: doing/' /workspace/tasks/fix-login/fix-login.md" }),
            json!({ "command": "cd /workspace/tasks && cat fix-login/fix-login.md\nls" }),
            json!({ "command": "rm -r tasks/fix-login" }),
            json!({ "file_path": "/workspace/tasks/fix-login/fix-login.md", "old_string": "a" }),
            json!({ "edits": [{ "path": "tasks/fix-login/fix-login.md" }] }),
            json!({ "description": "Edit `tasks/fix-login/fix-login.md`" }),
        ] {
            assert!(names_task(&input, &id), "{input}");
        }
        for input in [
            json!({ "command": "cat /workspace/tasks/fix-login-page/fix-login-page.md" }),
            json!({ "command": "cat tasks/do-fix-login/do-fix-login.md" }),
            json!({ "command": "cat tasks/fix-login.old/a.md" }),
            json!({ "command": "cat old-tasks/fix-login" }),
            json!({ "command": "cat fix-login/fix-login.md.bak" }),
            json!({ "command": "echo tasks/fix-login…" }),
            json!({ "command": "echo old-…\n[characters left out: 9]\n…tasks/fix-login" }),
            json!({ "command": "awk '{ print }' /workspace/tasks/*/*.md" }),
            json!({ "command": "git switch fix-login" }),
            json!({ "tasks/fix-login": 1 }),
            json!(null),
        ] {
            assert!(!names_task(&input, &id), "{input}");
        }
    }
}
