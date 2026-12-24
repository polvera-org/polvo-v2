-- Whether an event of anyone may start work, or only one of an allowed sender.
ALTER TABLE extension_connections ADD COLUMN open_to_everyone INTEGER NOT NULL DEFAULT 0;
-- What the settings page says about the events of a connection.
ALTER TABLE extension_connections ADD COLUMN last_event_at TEXT;
ALTER TABLE extension_connections ADD COLUMN last_error TEXT; -- of the last event, if it failed
ALTER TABLE extension_connections ADD COLUMN paused_until TEXT; -- over the limit per hour

-- A row is a workflow that the owner turned on for an event. Turning it off deletes the row,
-- and removing the connection deletes all of them.
CREATE TABLE event_subscriptions (
    space_id TEXT NOT NULL,
    extension_id TEXT NOT NULL,
    event TEXT NOT NULL, -- `<extension>.<event>`
    workflow TEXT NOT NULL, -- the file workflows/<workflow>.yaml
    agent_id TEXT NOT NULL, -- whose chat the event goes to
    -- Of the exact bytes of the file that the owner approved. Empty when the approval ended,
    -- because an agent made one of `agents` anew.
    approved_sha256 TEXT NOT NULL,
    agents TEXT NOT NULL, -- JSON: the ids of all agents of the approved content
    PRIMARY KEY (space_id, extension_id, event, workflow),
    FOREIGN KEY (space_id, extension_id)
        REFERENCES extension_connections(space_id, extension_id) ON DELETE CASCADE
);

-- The people that the owner allowed to start work, and the last ones who were refused. Only the
-- owner sets `allowed`.
CREATE TABLE extension_senders (
    space_id TEXT NOT NULL,
    extension_id TEXT NOT NULL,
    sender TEXT NOT NULL, -- the id that the service gives, not a name
    allowed INTEGER NOT NULL,
    -- The last event that was refused, so that the owner knows who it is. None for a sender
    -- that the owner typed in.
    event TEXT,
    preview TEXT,
    refused_at TEXT,
    PRIMARY KEY (space_id, extension_id, sender),
    FOREIGN KEY (space_id, extension_id)
        REFERENCES extension_connections(space_id, extension_id) ON DELETE CASCADE
);
