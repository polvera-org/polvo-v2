-- Where a message with the role `outside` came from: the extension that received it and the
-- sender's id in that service. Both empty for every other message.
ALTER TABLE messages ADD COLUMN source_service TEXT;
ALTER TABLE messages ADD COLUMN source_sender TEXT;
