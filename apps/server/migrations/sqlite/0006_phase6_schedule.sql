-- 0006_phase6_schedule.sql: Multiple attempts per node and fair claim metadata.

CREATE TABLE plan_attempts_v6 (
    id TEXT PRIMARY KEY,
    space_id TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    plan_run_id TEXT NOT NULL REFERENCES plan_runs(id) ON DELETE CASCADE,
    node_id TEXT NOT NULL,
    attempt_number INTEGER NOT NULL,
    child_thread_id TEXT,
    child_run_id TEXT,
    state TEXT NOT NULL,
    result_summary TEXT,
    claimed_at TEXT NOT NULL,
    finished_at TEXT,
    UNIQUE (plan_run_id, node_id, attempt_number)
);

INSERT INTO plan_attempts_v6 (
    id, space_id, plan_run_id, node_id, attempt_number,
    child_thread_id, child_run_id, state, result_summary, claimed_at, finished_at
)
SELECT
    id, space_id, plan_run_id, node_id, 1,
    child_thread_id, child_run_id, state, result_summary, claimed_at, finished_at
FROM plan_attempts;

DROP TABLE plan_attempts;
ALTER TABLE plan_attempts_v6 RENAME TO plan_attempts;

CREATE INDEX IF NOT EXISTS idx_plan_attempts_child_run
    ON plan_attempts(space_id, child_run_id);

CREATE INDEX IF NOT EXISTS idx_plan_attempts_running
    ON plan_attempts(space_id, state);

CREATE INDEX IF NOT EXISTS idx_plan_attempts_node
    ON plan_attempts(plan_run_id, node_id, attempt_number);

ALTER TABLE plan_runs ADD COLUMN last_claimed_at TEXT;
