-- 0007_phase6_revise.sql: Durable live graph revision log and operation ids.

CREATE TABLE IF NOT EXISTS plan_revisions (
    id TEXT PRIMARY KEY,
    space_id TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    plan_run_id TEXT NOT NULL REFERENCES plan_runs(id) ON DELETE CASCADE,
    operation_id TEXT NOT NULL,
    graph_revision INTEGER NOT NULL,
    reason TEXT NOT NULL,
    created_at TEXT NOT NULL,
    UNIQUE (space_id, plan_run_id, operation_id)
);

CREATE INDEX IF NOT EXISTS idx_plan_revisions_run
    ON plan_revisions(plan_run_id, graph_revision);
