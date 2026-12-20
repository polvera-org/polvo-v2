-- Pages no longer replay events, so nothing reads the events that a thread
-- snapshot does not read. `spaces.min_cursor` stays: it costs nothing, and
-- SQLite cannot drop a column only if it exists.

DELETE FROM events WHERE kind NOT IN ('tool.started', 'tool.finished', 'agent_files.synced');
