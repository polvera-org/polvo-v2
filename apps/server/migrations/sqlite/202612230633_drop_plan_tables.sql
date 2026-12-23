-- Nothing runs a plan any more: a plan is a file, and a teammate's turn is a run with a parent
-- (runs.parent_thread_id). The runs and steps of old plans are not kept. Children first.

DROP TABLE IF EXISTS plan_notifications;
DROP TABLE IF EXISTS plan_revisions;
DROP TABLE IF EXISTS plan_attempts;
DROP TABLE IF EXISTS plan_nodes;
DROP TABLE IF EXISTS plan_runs;
