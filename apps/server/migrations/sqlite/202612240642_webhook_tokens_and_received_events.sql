-- The path of an extension's webhook in a space is `/webhooks/<webhook_token>`: random, so
-- it names neither the space nor the extension. A connection gets one when it is first
-- saved and keeps it until it is removed.
ALTER TABLE extension_connections ADD COLUMN webhook_token TEXT;
UPDATE extension_connections SET webhook_token = lower(hex(randomblob(32)));
CREATE UNIQUE INDEX idx_extension_connections_webhook_token
    ON extension_connections(webhook_token);

-- A webhook request whose signature was checked, as it came and in the order it came, for
-- `receive` to read later. Removing the connection removes what it received.
CREATE TABLE received_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    space_id TEXT NOT NULL,
    extension_id TEXT NOT NULL,
    -- The signature that was checked. The same request sent again has the same one.
    delivery_key TEXT NOT NULL,
    headers_json TEXT NOT NULL, -- a JSON object of texts, by the header's name in lowercase
    body TEXT NOT NULL,
    received_at TEXT NOT NULL,
    UNIQUE (space_id, extension_id, delivery_key),
    FOREIGN KEY (space_id, extension_id)
        REFERENCES extension_connections(space_id, extension_id) ON DELETE CASCADE
);
