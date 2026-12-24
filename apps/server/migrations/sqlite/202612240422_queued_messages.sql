-- What the owner sent to a chat while its agent worked. A row waits until the chat is free, then
-- all the rows of the chat become one message and are removed. They go with their chat.
CREATE TABLE queued_messages (
    id TEXT PRIMARY KEY,
    space_id TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    thread_id TEXT NOT NULL REFERENCES threads(id) ON DELETE CASCADE,
    text TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX idx_queued_messages_thread ON queued_messages(space_id, thread_id);
