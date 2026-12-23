-- A run that an agent gave to a teammate names the chat and the turn that gave it.
-- Every other run has no parent.
ALTER TABLE runs ADD COLUMN parent_thread_id TEXT;
ALTER TABLE runs ADD COLUMN parent_run_id TEXT;
-- When the result reached the parent chat. Empty while it is owed.
ALTER TABLE runs ADD COLUMN result_delivered_at TEXT;
CREATE INDEX idx_runs_parent ON runs(space_id, parent_thread_id) WHERE parent_thread_id IS NOT NULL;
