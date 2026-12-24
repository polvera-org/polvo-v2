-- With `idx_events_tool_started`, finds all tool calls of a run without reading every event of the
-- space.
CREATE INDEX idx_events_tool_finished ON events(run_id) WHERE kind = 'tool.finished';
