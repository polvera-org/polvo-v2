-- The turn that is asked to take this message now. While that turn runs, the message cannot be
-- edited or removed: the agent may already have it. It still waits if the turn ends without it.
ALTER TABLE queued_messages ADD COLUMN offered_to_run_id TEXT;
