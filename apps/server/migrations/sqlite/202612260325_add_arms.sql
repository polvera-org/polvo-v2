-- The owner's computers that joined this hub. They belong to the hub, not to a space.
CREATE TABLE arms (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE, -- SHA-256; only the arm has the token
    joined_at TEXT NOT NULL
);
