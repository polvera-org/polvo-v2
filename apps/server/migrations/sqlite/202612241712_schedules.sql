-- When the owner wants an event of Polvo's own to come. What it starts is a row of
-- event_subscriptions for the event `polvo.schedule-<id>`.
CREATE TABLE schedules (
    -- Never used again: a new schedule is not the event of one that was removed.
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    space_id TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    days TEXT NOT NULL, -- JSON: some of "mon" to "sun"
    at TEXT NOT NULL, -- HH:MM in `zone`
    zone TEXT NOT NULL, -- a name of the IANA database, such as Europe/Lisbon
    next_at TEXT NOT NULL, -- UTC
    created_at TEXT NOT NULL
);
CREATE INDEX idx_schedules_space ON schedules(space_id);
