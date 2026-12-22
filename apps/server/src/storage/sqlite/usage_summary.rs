use anyhow::Result;
use chrono::{Datelike, Local, TimeZone, Utc};
use rusqlite::{Connection, params};

use crate::types::{
    API_VERSION, AgentId, OverviewAgentActivity, SpaceId, SpaceUsageSummaryResponse,
    is_subscription,
};

pub fn load_space_usage_summary(
    conn: &Connection,
    space_id: &SpaceId,
) -> Result<SpaceUsageSummaryResponse> {
    let month_start = local_month_start();
    // The stored input holds the cache tokens too.
    let (new_input, cache, output, cost): (i64, i64, i64, i64) = conn.query_row(
        "SELECT COALESCE(SUM(input_tokens - cache_read_tokens - cache_write_tokens), 0),
                COALESCE(SUM(cache_read_tokens + cache_write_tokens), 0),
                COALESCE(SUM(output_tokens), 0),
                COALESCE(SUM(cost_nanousd), 0)
         FROM usage_records WHERE space_id = ?1 AND created_at >= ?2",
        params![space_id, month_start],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let active_runs: i64 = conn.query_row(
        "SELECT COUNT(*) FROM runs WHERE space_id = ?1 AND status IN ('queued', 'running', 'starting')",
        params![space_id],
        |r| r.get(0),
    )?;
    let active_agents = load_active_agents(conn, space_id)?;
    let waiting_agents = load_waiting_agents(conn, space_id, &active_agents)?;
    Ok(SpaceUsageSummaryResponse {
        v: API_VERSION,
        space_id: space_id.clone(),
        month_new_input_tokens: new_input as u64,
        month_cache_tokens: cache as u64,
        month_output_tokens: output as u64,
        month_reported_cost_nanousd: cost,
        providers_without_cost: load_providers_without_cost(conn, space_id, &month_start)?,
        month_start,
        active_runs: active_runs as usize,
        active_agents,
        waiting_agents,
    })
}

/// The pay-per-use providers that answered since `month_start` without saying what it cost.
fn load_providers_without_cost(
    conn: &Connection,
    space_id: &SpaceId,
    month_start: &str,
) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT provider FROM usage_records
         WHERE space_id = ?1 AND created_at >= ?2 AND cost_nanousd IS NULL ORDER BY provider",
    )?;
    let mut providers = stmt
        .query_map(params![space_id, month_start], |row| row.get(0))?
        .collect::<std::result::Result<Vec<String>, _>>()?;
    providers.retain(|provider| !is_subscription(provider));
    Ok(providers)
}

/// The start of this month where the server runs, in UTC.
fn local_month_start() -> String {
    let now = Local::now();
    let start = Local
        .with_ymd_and_hms(now.year(), now.month(), 1, 0, 0, 0)
        .earliest()
        .unwrap_or(now);
    start
        .with_timezone(&Utc)
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// The runs that have not ended, oldest first.
pub fn load_active_agents(
    conn: &Connection,
    space_id: &SpaceId,
) -> Result<Vec<OverviewAgentActivity>> {
    let mut stmt = conn.prepare(
        "SELECT r.agent_id, r.thread_id, r.id, r.status, r.started_at, COALESCE(m.text, '')
         FROM runs r
         LEFT JOIN messages m ON m.id = r.user_message_id
         WHERE r.space_id = ?1 AND r.status IN ('queued', 'running', 'starting')
         ORDER BY r.created_at ASC",
    )?;
    let rows = stmt.query_map(params![space_id], |row| {
        let task: String = row.get(5)?;
        Ok(OverviewAgentActivity {
            agent_id: row.get::<_, AgentId>(0)?.without_space(space_id),
            thread_id: row.get(1)?,
            run_id: row.get(2)?,
            status: row.get(3)?,
            started_at: row.get(4)?,
            task: compact_task(&task),
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

fn load_waiting_agents(
    conn: &Connection,
    space_id: &SpaceId,
    active: &[OverviewAgentActivity],
) -> Result<Vec<OverviewAgentActivity>> {
    let mut stmt = conn.prepare(
        "SELECT COALESCE(parent_agent_id, dispatcher_agent_id), COALESCE(parent_thread_id, ''), id, status, created_at, COALESCE(title, 'Plan')
         FROM plan_runs
         WHERE space_id = ?1 AND status IN ('queued', 'running')",
    )?;
    let rows = stmt.query_map(params![space_id], |row| {
        Ok(OverviewAgentActivity {
            agent_id: row.get::<_, AgentId>(0)?.without_space(space_id),
            thread_id: row.get(1)?,
            run_id: row.get(2)?,
            status: "waiting_for_children".to_string(),
            started_at: row.get(4)?,
            task: row.get(5)?,
        })
    })?;
    let mut waiting = Vec::new();
    for row in rows {
        let item = row?;
        if active.iter().any(|a| a.agent_id == item.agent_id) {
            continue;
        }
        if waiting
            .iter()
            .any(|w: &OverviewAgentActivity| w.agent_id == item.agent_id)
        {
            continue;
        }
        waiting.push(item);
    }
    Ok(waiting)
}

fn compact_task(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= 80 {
        return line;
    }
    format!("{}…", line.chars().take(80).collect::<String>())
}
