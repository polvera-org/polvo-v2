-- 0009_phase6_resume.sql: Track once-only parent resumes after child results.

ALTER TABLE plan_notifications ADD COLUMN resumed_at TEXT;

CREATE INDEX IF NOT EXISTS idx_plan_notifications_unresumed
    ON plan_notifications(space_id, parent_thread_id, resumed_at, created_at);
