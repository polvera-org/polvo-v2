-- 0002_phase2_spaces.sql: Polvo v2 Phase 2 spaces, local project bindings, wiki graph & checkpoints

ALTER TABLE spaces ADD COLUMN root_path TEXT NOT NULL DEFAULT '';
ALTER TABLE spaces ADD COLUMN portable_id TEXT NOT NULL DEFAULT '';
ALTER TABLE spaces ADD COLUMN main_agent_id TEXT NOT NULL DEFAULT 'polvo';
ALTER TABLE spaces ADD COLUMN default_model TEXT NOT NULL DEFAULT '';
ALTER TABLE spaces ADD COLUMN is_clone INTEGER NOT NULL DEFAULT 0;

CREATE INDEX IF NOT EXISTS idx_spaces_root_path ON spaces(root_path);
CREATE INDEX IF NOT EXISTS idx_spaces_portable_id ON spaces(portable_id);

-- Local project bindings outside Git (canonical host paths never written to projects/<id>.yaml).
CREATE TABLE IF NOT EXISTS space_projects (
    space_id TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL,
    alias TEXT NOT NULL,
    local_path TEXT NOT NULL,
    kind TEXT NOT NULL, -- 'git_repo' | 'ordinary_folder' | 'subfolder'
    created_at TEXT NOT NULL,
    PRIMARY KEY (space_id, project_id)
);

CREATE INDEX IF NOT EXISTS idx_space_projects_space ON space_projects(space_id);

-- Explicit local profile links on this installation (never inferred by name or auto-linked on clone).
CREATE TABLE IF NOT EXISTS agent_profiles (
    profile_id TEXT PRIMARY KEY,
    display_name TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS space_agent_links (
    space_id TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    agent_id TEXT NOT NULL,
    profile_id TEXT NOT NULL REFERENCES agent_profiles(profile_id) ON DELETE CASCADE,
    last_synced_revision TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    PRIMARY KEY (space_id, agent_id)
);

-- Derived wiki metadata & link graph (outside Git, rebuildable from wiki/*.md).
CREATE TABLE IF NOT EXISTS wiki_notes (
    space_id TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    title TEXT NOT NULL,
    headings_json TEXT NOT NULL,
    excerpt TEXT NOT NULL,
    revision TEXT NOT NULL,
    body TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (space_id, path)
);

CREATE TABLE IF NOT EXISTS wiki_links (
    space_id TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    source_path TEXT NOT NULL,
    raw_target TEXT NOT NULL,
    resolved_path TEXT, -- NULL if unresolved or ambiguous
    status TEXT NOT NULL, -- 'resolved' | 'unresolved' | 'ambiguous'
    display_text TEXT NOT NULL,
    heading TEXT,
    PRIMARY KEY (space_id, source_path, raw_target, display_text)
);

CREATE INDEX IF NOT EXISTS idx_wiki_links_target ON wiki_links(space_id, resolved_path);

CREATE TABLE IF NOT EXISTS wiki_index_state (
    space_id TEXT PRIMARY KEY REFERENCES spaces(id) ON DELETE CASCADE,
    backend TEXT NOT NULL, -- 'qmd' | 'sqlite_fts' | 'unavailable'
    status TEXT NOT NULL, -- 'ready' | 'indexing' | 'stale' | 'unavailable'
    note_count INTEGER NOT NULL DEFAULT 0,
    last_indexed_at TEXT,
    last_error TEXT
);

-- Serialized Git checkpoint queue & recovery log (outside Git).
CREATE TABLE IF NOT EXISTS git_checkpoints (
    id TEXT PRIMARY KEY,
    space_id TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    repo_path TEXT NOT NULL,
    actor TEXT NOT NULL,
    purpose TEXT NOT NULL,
    status TEXT NOT NULL, -- 'pending' | 'committed' | 'paused' | 'failed'
    commit_sha TEXT,
    error_message TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_git_checkpoints_space ON git_checkpoints(space_id, status);
