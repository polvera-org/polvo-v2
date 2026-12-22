-- How the step ended whose result a `teammate` message brings. Empty for a task.
ALTER TABLE messages ADD COLUMN step_outcome TEXT;
