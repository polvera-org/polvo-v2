use anyhow::Result;
use rusqlite::{OptionalExtension, params};

use super::Storage;
use super::threads::{fold_tool_calls, message_from_row, run_from_row, tool_event_from_row};
use crate::types::{
    API_VERSION, CostProvenance, RunId, RunRecord, RunTrace, SpaceId, TraceLeftOut, TraceMessage,
    TraceTeammateTurn, TraceToolCall, TraceUsage, TraceUsed,
};

/// How many entries each list of a trace holds at most: the last ones.
const MOST_ENTRIES: usize = 500;
/// How many bytes of messages, tool inputs and tool outputs a trace holds at most.
const MOST_TEXT: usize = 1024 * 1024;

impl Storage {
    /// What is stored about one turn, or `None` if the space has no turn with this id.
    pub fn get_run_trace(&self, space_id: &SpaceId, run_id: &RunId) -> Result<Option<RunTrace>> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        // One state of the database for all the queries, so the parts fit each other.
        let conn = conn.unchecked_transaction()?;
        let turn = conn
            .query_row(
                "SELECT id, space_id, thread_id, agent_id, user_message_id, status, outcome,
                        error_code, error_message, input_tokens, output_tokens,
                        created_at, started_at, finished_at
                 FROM runs WHERE id = ?1 AND space_id = ?2",
                params![run_id, space_id],
                run_from_row,
            )
            .optional()?;
        let Some(mut turn) = turn else {
            return Ok(None);
        };
        turn.agent_id = turn.agent_id.without_space(space_id);

        let mut messages = conn
            .prepare(
                "SELECT id, space_id, thread_id, run_id, role, text, status, created_at,
                        updated_at, from_thread_id, step_outcome, source_service, source_sender
                 FROM messages WHERE space_id = ?1 AND thread_id = ?2 AND run_id = ?3
                 ORDER BY created_at, rowid",
            )?
            .query_map(params![space_id, turn.thread_id, run_id], message_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut stmt = conn.prepare(
            // One part for each kind, so that each reads the run's own rows from its index.
            // With `+space_id`, SQLite does not take the space's index instead.
            "SELECT run_id, kind, data_json, created_at, cursor FROM events
             WHERE run_id = ?1 AND +space_id = ?2 AND kind = 'tool.started'
             UNION ALL
             SELECT run_id, kind, data_json, created_at, cursor FROM events
             WHERE run_id = ?1 AND +space_id = ?2 AND kind = 'tool.finished'
             ORDER BY cursor",
        )?;
        let events = stmt.query_map(params![run_id, space_id], tool_event_from_row)?;
        let mut tools = fold_tool_calls(events)?;

        let mut usage = conn
            .prepare(
                "SELECT served_model, provider, account_alias, input_tokens, output_tokens,
                        cache_read_tokens, cache_write_tokens, cost_nanousd, cost_provenance,
                        created_at
                 FROM usage_records WHERE run_id = ?1 AND +space_id = ?2
                 ORDER BY created_at, rowid",
            )?
            .query_map(params![run_id, space_id], |row| {
                Ok(TraceUsage {
                    model: row.get(0)?,
                    provider: row.get(1)?,
                    account_alias: row.get(2)?,
                    input_tokens: row.get::<_, i64>(3)? as u64,
                    output_tokens: row.get::<_, i64>(4)? as u64,
                    cache_read_tokens: row.get::<_, i64>(5)? as u64,
                    cache_write_tokens: row.get::<_, i64>(6)? as u64,
                    cost_nanousd: row.get(7)?,
                    cost_provenance: row.get(8)?,
                    at: row.get(9)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut teammate_turns = conn
            .prepare(
                "SELECT r.id, r.space_id, r.thread_id, r.agent_id, r.user_message_id, r.status,
                        r.outcome, r.error_code, r.error_message, r.input_tokens,
                        r.output_tokens, r.created_at, r.started_at, r.finished_at, t.title
                 FROM runs r JOIN threads t ON t.id = r.thread_id
                 WHERE r.space_id = ?1 AND r.parent_thread_id = ?2 AND r.parent_run_id = ?3
                 ORDER BY r.created_at, r.rowid",
            )?
            .query_map(params![space_id, turn.thread_id, run_id], |row| {
                let mut turn: RunRecord = run_from_row(row)?;
                turn.agent_id = turn.agent_id.without_space(space_id);
                Ok(TraceTeammateTurn {
                    title: row.get(14)?,
                    turn,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        // Before the list is cut, so that a long turn has its whole cost.
        let used = sum_of(&usage);
        let left_out = TraceLeftOut {
            messages: keep_last(&mut messages),
            tools: keep_last(&mut tools),
            usage: keep_last(&mut usage),
            teammate_turns: keep_last(&mut teammate_turns),
        };
        // The end of a turn says how it went, so the newest take their room first. The messages
        // are before the tool calls, and the one that asked is before the other messages.
        let mut room = MOST_TEXT;
        let mut messages: Vec<_> = messages
            .into_iter()
            .map(|message| TraceMessage {
                message,
                cut: false,
            })
            .collect();
        let mut by_claim: Vec<_> = messages.iter_mut().rev().collect();
        by_claim.sort_by_key(|entry| entry.message.id != turn.user_message_id);
        for entry in by_claim {
            entry.cut = fit(&mut entry.message.text, &mut room);
        }
        let mut tools: Vec<_> = tools
            .into_iter()
            .rev()
            .map(|mut call| {
                let mut cut = false;
                let input = call.input.to_string().len();
                if input <= room {
                    room -= input;
                } else {
                    call.input = serde_json::Value::Null;
                    cut = true;
                }
                if let Some(output) = &mut call.output {
                    cut |= fit(output, &mut room);
                }
                TraceToolCall { call, cut }
            })
            .collect();
        tools.reverse();

        Ok(Some(RunTrace {
            v: API_VERSION,
            space_id: space_id.clone(),
            turn,
            messages,
            tools,
            usage,
            used,
            teammate_turns,
            left_out,
        }))
    }
}

fn sum_of(usage: &[TraceUsage]) -> Option<TraceUsed> {
    if usage.is_empty() {
        return None;
    }
    let mut used = TraceUsed::default();
    for one in usage {
        if !used.models.contains(&one.model) {
            used.models.push(one.model.clone());
        }
        used.input_tokens += one.input_tokens;
        used.output_tokens += one.output_tokens;
        used.cache_read_tokens += one.cache_read_tokens;
        used.cache_write_tokens += one.cache_write_tokens;
        match one.cost_nanousd {
            Some(cost) => {
                *used.cost_nanousd.get_or_insert(0) += cost;
                used.estimated |= one.cost_provenance == CostProvenance::Estimated;
            }
            None => used.without_cost += 1,
        }
    }
    Some(used)
}

/// Drops what is over the most entries, and says how many that were.
fn keep_last<T>(list: &mut Vec<T>) -> u64 {
    let over = list.len().saturating_sub(MOST_ENTRIES);
    list.drain(..over);
    over as u64
}

/// Takes the room that a text needs, or cuts it to the room that is left. Says whether it cut.
fn fit(text: &mut String, room: &mut usize) -> bool {
    if text.len() <= *room {
        *room -= text.len();
        return false;
    }
    let mut end = *room;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text.push('…');
    *room = 0;
    true
}
