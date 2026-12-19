-- 0005_phase6_plans.sql: Durable plan runs, node attempts, and parent notifications.

CREATE TABLE IF NOT EXISTS plan_runs (
    id TEXT PRIMARY KEY,
    space_id TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    operation_id TEXT NOT NULL,
    parent_thread_id TEXT,
    parent_run_id TEXT,
    dispatcher_agent_id TEXT NOT NULL,
    root_agent_id TEXT NOT NULL,
    parent_agent_id TEXT,
    ancestry_json TEXT NOT NULL DEFAULT '[]',
    depth INTEGER NOT NULL DEFAULT 0,
    source_path TEXT,
    source_revision TEXT NOT NULL,
    source_bytes BLOB NOT NULL,
    title TEXT,
    goal TEXT,
    graph_revision INTEGER NOT NULL DEFAULT 1,
    status TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (space_id, operation_id)
);

CREATE INDEX IF NOT EXISTS idx_plan_runs_space
    ON plan_runs(space_id, created_at);

CREATE TABLE IF NOT EXISTS plan_nodes (
    plan_run_id TEXT NOT NULL REFERENCES plan_runs(id) ON DELETE CASCADE,
    node_id TEXT NOT NULL,
    phase TEXT NOT NULL,
    agent_id TEXT NOT NULL,
    title TEXT NOT NULL,
    detail TEXT,
    artifact TEXT,
    depends_on_json TEXT NOT NULL,
    state TEXT NOT NULL,
    child_thread_id TEXT,
    child_run_id TEXT,
    attempt_id TEXT,
    depth INTEGER NOT NULL,
    ancestry_json TEXT NOT NULL,
    PRIMARY KEY (plan_run_id, node_id)
);

CREATE TABLE IF NOT EXISTS plan_attempts (
    id TEXT PRIMARY KEY,
    space_id TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    plan_run_id TEXT NOT NULL REFERENCES plan_runs(id) ON DELETE CASCADE,
    node_id TEXT NOT NULL,
    child_thread_id TEXT,
    child_run_id TEXT,
    state TEXT NOT NULL,
    result_summary TEXT,
    claimed_at TEXT NOT NULL,
    finished_at TEXT,
    UNIQUE (plan_run_id, node_id)
);

CREATE INDEX IF NOT EXISTS idx_plan_attempts_child_run
    ON plan_attempts(space_id, child_run_id);

CREATE INDEX IF NOT EXISTS idx_plan_attempts_running
    ON plan_attempts(space_id, state);

CREATE TABLE IF NOT EXISTS plan_notifications (
    id TEXT PRIMARY KEY,
    space_id TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    plan_run_id TEXT NOT NULL REFERENCES plan_runs(id) ON DELETE CASCADE,
    attempt_id TEXT NOT NULL UNIQUE,
    parent_thread_id TEXT,
    parent_run_id TEXT,
    node_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_plan_notifications_parent
    ON plan_notifications(space_id, parent_thread_id, created_at);
