//! The event of Polvo's own for a task that moved to done.

use anyhow::{Error, Result};
use serde_json::json;
use tracing::error;

use super::events::{event_to_save, save_events};
use crate::delegation::title_of;
use crate::extensions::ReceivedEvent;
use crate::storage::{DoneTask, Storage};
use crate::types::{SpaceId, TaskStatus};

/// Saves a `polvo.task-done` for each task, in one transaction: a push can finish a thousand, and
/// one by one they keep every other writer waiting. Returns whether there is work for the worker on
/// events. What cannot be saved is lost, and only logged: the tasks have moved all the same.
pub fn save_tasks_done(storage: &Storage, space_id: &SpaceId, done: &[DoneTask]) -> bool {
    let (mut events, mut tasks) = (Vec::new(), Vec::new());
    for task in done {
        match event_of_task(task).and_then(|event| event_to_save(&event)) {
            Ok(event) => {
                events.push(event);
                tasks.push(task.task_id.as_str());
            }
            Err(err) => {
                let (task, error) = (&task.task_id, format!("{err:#}"));
                error!(%space_id, %task, %error, "a task that is done raised no event");
            }
        }
    }
    if events.is_empty() {
        return false;
    }
    save_events(storage, space_id, &events).unwrap_or_else(|err| {
        let error = format!("{err:#}");
        error!(%space_id, ?tasks, %error, "tasks that are done raised no event");
        false
    })
}

/// The title and the id are what an agent wrote. They reach a prompt only as the text and the data
/// of an event, which are quoted there as from outside.
fn event_of_task(done: &DoneTask) -> Result<ReceivedEvent> {
    let DoneTask {
        change_id,
        task_id,
        title,
        actor,
    } = done;
    // A very long one would take the event over its limit, and the event would be lost.
    let title = title_of(title);
    Ok(ReceivedEvent {
        event: "polvo.task-done".parse().map_err(Error::msg)?,
        id: change_id.to_string(),
        // Not the bare id: a task can have the name of another event's conversation.
        conversation: format!("task-{task_id}"),
        from: actor.clone(),
        text: format!("The task \"{title}\" ({task_id}) moved to done. Moved by: {actor}."),
        data: json!({
            "task": task_id,
            "title": title,
            "status": TaskStatus::Done,
            "actor": actor,
        }),
        restricted: false,
    })
}
