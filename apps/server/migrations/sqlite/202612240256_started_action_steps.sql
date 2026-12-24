-- The tries of workflow steps that started an action, by the key of the try
-- (`<run>:<step>:<attempt>`). The engine runs a step again with the same key after a restart.
-- An action may post or pay, so a key that is already here is not run a second time.
CREATE TABLE started_action_steps (
    step_key TEXT PRIMARY KEY,
    started_at TEXT NOT NULL
);
