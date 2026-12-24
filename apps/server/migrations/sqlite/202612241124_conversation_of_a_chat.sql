-- The conversation in another service that a chat is of, such as a Slack thread: the extension
-- and the key that its `receive` gives. Both empty for every other chat. An agent has one chat
-- for each conversation, and the next message finds it here.
ALTER TABLE threads ADD COLUMN service TEXT;
ALTER TABLE threads ADD COLUMN conversation TEXT;
CREATE UNIQUE INDEX idx_threads_conversation
    ON threads(space_id, agent_id, service, conversation) WHERE conversation IS NOT NULL;
