CREATE TABLE IF NOT EXISTS proposal_notices (
    id TEXT PRIMARY KEY,
    space_id TEXT NOT NULL,
    agent_id TEXT NOT NULL,
    thread_id TEXT,
    proposal_id TEXT NOT NULL,
    decision TEXT NOT NULL,
    feedback TEXT,
    created_at TEXT NOT NULL,
    delivered_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_proposal_notices_undelivered
    ON proposal_notices (space_id, agent_id, delivered_at);
