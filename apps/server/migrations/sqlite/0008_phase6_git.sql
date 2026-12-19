-- 0008_phase6_git.sql: Durable Git writer leases, isolated checkouts, and deferred turns.

CREATE TABLE IF NOT EXISTS git_leases (
    id TEXT PRIMARY KEY,
    canonical_path TEXT NOT NULL,
    owner_kind TEXT NOT NULL,
    owner_id TEXT NOT NULL,
    space_id TEXT,
    run_id TEXT,
    mode TEXT NOT NULL,
    checkout_path TEXT NOT NULL,
    base_commit TEXT,
    target_branch TEXT,
    outstanding_json TEXT NOT NULL DEFAULT '[]',
    state TEXT NOT NULL,
    created_at TEXT NOT NULL,
    released_at TEXT
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_git_live_writer
    ON git_leases(canonical_path)
    WHERE state = 'held' AND mode = 'live';

CREATE INDEX IF NOT EXISTS idx_git_leases_owner
    ON git_leases(owner_id, state);

CREATE INDEX IF NOT EXISTS idx_git_leases_run
    ON git_leases(run_id, state);

CREATE TABLE IF NOT EXISTS git_checkouts (
    id TEXT PRIMARY KEY,
    lease_id TEXT NOT NULL,
    canonical_path TEXT NOT NULL,
    checkout_path TEXT NOT NULL,
    branch TEXT NOT NULL,
    base_commit TEXT NOT NULL,
    target_branch TEXT NOT NULL,
    owner_id TEXT NOT NULL,
    outstanding_json TEXT NOT NULL DEFAULT '[]',
    state TEXT NOT NULL,
    result_commit TEXT,
    remote_status TEXT,
    verification TEXT,
    published INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    cleaned_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_git_checkouts_path
    ON git_checkouts(canonical_path, state);

CREATE TABLE IF NOT EXISTS git_deferred (
    id TEXT PRIMARY KEY,
    space_id TEXT NOT NULL,
    owner_kind TEXT NOT NULL,
    owner_id TEXT NOT NULL,
    run_id TEXT,
    thread_id TEXT,
    agent_id TEXT,
    text TEXT,
    native_session_id TEXT,
    readonly_dir TEXT,
    paths_json TEXT NOT NULL,
    reason TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_git_deferred_space
    ON git_deferred(space_id, created_at);
