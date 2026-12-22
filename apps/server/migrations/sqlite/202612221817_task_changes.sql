-- Every change of a task's status, with the run that made it when that is certain. The status itself
-- stays in the file. A deleted chat takes its runs along but not these rows, so there are no
-- foreign keys to them.
CREATE TABLE task_changes (
    id         INTEGER PRIMARY KEY,
    space_id   TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    task_id    TEXT NOT NULL,
    title      TEXT NOT NULL, -- as it was then
    status     TEXT NOT NULL, -- todo | doing | done | deleted
    actor      TEXT NOT NULL, -- owner | the id of an agent | agent, when it is not known which one
    run_id     TEXT,
    thread_id  TEXT,          -- the chat of the run
    created_at TEXT NOT NULL
);
CREATE INDEX idx_task_changes_task ON task_changes(space_id, task_id);

-- When Polvo first looked at the tasks of a space. The rows of that moment are where the tasks
-- stood, not changes.
ALTER TABLE spaces ADD COLUMN task_changes_since TEXT;

-- Finds the tool calls of the active runs without reading every event of the space.
CREATE INDEX idx_events_tool_started ON events(run_id) WHERE kind = 'tool.started';
