-- How far the work on a saved request is: `received` until `receive` has read it, then
-- `accepted` while its workflows have to run, and `done`. A done row keeps only what tells a
-- repeat, for a few days.
ALTER TABLE received_events ADD COLUMN state TEXT NOT NULL DEFAULT 'received';
-- The service's id of the event. The service signs a retry anew but keeps this.
ALTER TABLE received_events ADD COLUMN event_id TEXT;
ALTER TABLE received_events ADD COLUMN event_json TEXT; -- of an accepted one: what `receive` made
-- Why it still waits, when Polvo tried to go on with it and could not.
ALTER TABLE received_events ADD COLUMN waiting_error TEXT;
CREATE UNIQUE INDEX idx_received_events_event_id
    ON received_events(space_id, extension_id, event_id);
CREATE INDEX idx_received_events_to_do ON received_events(state, id) WHERE state <> 'done';

-- A workflow that was started for an event. Without the row, a restart would run it again, and
-- the limit per hour would have nothing to count.
CREATE TABLE event_runs (
    received_event INTEGER NOT NULL REFERENCES received_events(id) ON DELETE CASCADE,
    workflow TEXT NOT NULL,
    started_at TEXT NOT NULL,
    PRIMARY KEY (received_event, workflow)
);
