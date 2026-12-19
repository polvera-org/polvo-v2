-- 0004_phase5_proposals.sql: Identity/config proposals persisted outside Git.

CREATE TABLE IF NOT EXISTS proposals (
    id TEXT PRIMARY KEY,
    space_id TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    agent_id TEXT NOT NULL,
    thread_id TEXT,
    run_id TEXT,
    group_id TEXT NOT NULL,
    state TEXT NOT NULL, -- pending | applied | rejected | steered | superseded
    reason TEXT NOT NULL DEFAULT '',
    steer_feedback TEXT,
    requested_access_json TEXT NOT NULL DEFAULT '[]',
    content_hash TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    resolved_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_proposals_space_state
    ON proposals(space_id, state, created_at);

CREATE INDEX IF NOT EXISTS idx_proposals_thread
    ON proposals(space_id, thread_id, created_at);

CREATE INDEX IF NOT EXISTS idx_proposals_dedupe
    ON proposals(space_id, agent_id, content_hash, state);

CREATE TABLE IF NOT EXISTS proposal_files (
    proposal_id TEXT NOT NULL REFERENCES proposals(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    base_revision TEXT NOT NULL,
    proposed_bytes BLOB NOT NULL,
    diff_text TEXT NOT NULL,
    PRIMARY KEY (proposal_id, path)
);
