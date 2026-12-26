-- The last time the hub heard from the arm. NULL: it joined and never connected.
ALTER TABLE arms ADD COLUMN last_seen_at TEXT;
