-- 0003_phase4_runtime.sql: Encrypted provider accounts, service credentials, space Git auth, and billing-deduped usage records

-- Reusable AI provider accounts on this installation (secrets AES-256-GCM encrypted, never in Git or React).
CREATE TABLE IF NOT EXISTS provider_accounts (
    id TEXT PRIMARY KEY,
    provider TEXT NOT NULL, -- 'subq' | 'openrouter' | 'opencode_go' | 'openai' | 'anthropic' | 'chatgpt_siwc'
    alias TEXT NOT NULL,
    encrypted_secret TEXT NOT NULL,
    metadata_json TEXT NOT NULL DEFAULT '{}',
    billing_space_id TEXT,
    monthly_fee_cents INTEGER NOT NULL DEFAULT 0,
    currency TEXT NOT NULL DEFAULT 'USD',
    billing_month TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_provider_accounts_provider_alias
    ON provider_accounts(provider, alias);

-- Per-space agent-usable service credentials (proxied by credential broker; never in guest env or Git).
CREATE TABLE IF NOT EXISTS service_credentials (
    id TEXT PRIMARY KEY,
    space_id TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    alias TEXT NOT NULL,
    upstream_origin TEXT NOT NULL, -- exact HTTPS (or localhost test) origin, e.g. https://api.linear.app
    scheme TEXT NOT NULL, -- 'bearer' | 'api_key_header' | 'basic'
    header_name TEXT NOT NULL DEFAULT 'Authorization',
    encrypted_secret TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_service_credentials_space_alias
    ON service_credentials(space_id, alias);

-- Optional space-level Git PAT identity (separate from service credentials).
CREATE TABLE IF NOT EXISTS space_git_auth (
    space_id TEXT PRIMARY KEY REFERENCES spaces(id) ON DELETE CASCADE,
    provider_host TEXT NOT NULL, -- e.g. github.com
    username TEXT NOT NULL DEFAULT 'x-access-token',
    encrypted_token TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

-- Billing-deduplicated usage records (one per model response; dedupe_key prevents double-counting).
CREATE TABLE IF NOT EXISTS usage_records (
    dedupe_key TEXT PRIMARY KEY,
    space_id TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    agent_id TEXT NOT NULL,
    thread_id TEXT NOT NULL,
    run_id TEXT NOT NULL,
    provider TEXT NOT NULL,
    account_alias TEXT NOT NULL,
    served_model TEXT NOT NULL,
    input_tokens INTEGER NOT NULL DEFAULT 0,
    output_tokens INTEGER NOT NULL DEFAULT 0,
    cache_read_tokens INTEGER NOT NULL DEFAULT 0,
    cache_write_tokens INTEGER NOT NULL DEFAULT 0,
    cost_nanousd INTEGER,
    cost_provenance TEXT NOT NULL DEFAULT 'unknown', -- 'reported' | 'estimated' | 'unknown'
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_usage_records_space ON usage_records(space_id, created_at);
CREATE INDEX IF NOT EXISTS idx_usage_records_run ON usage_records(run_id);
