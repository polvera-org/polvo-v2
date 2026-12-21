-- The teammate's chat that a message with role `teammate` came from: the result of a delegated step.
ALTER TABLE messages ADD COLUMN from_thread_id TEXT;
