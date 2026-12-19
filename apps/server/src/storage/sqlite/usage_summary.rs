use anyhow::Result;
use chrono::{Datelike, Local, TimeZone, Utc};
use rusqlite::{Connection, params};

use super::portable_agent_id;
use crate::types::{API_VERSION, OverviewAgentActivity, SpaceUsageSummaryResponse, UsageRecord};

pub fn load_space_usage_summary(
    conn: &Connection,
    space_id: &str,
) -> Result<SpaceUsageSummaryResponse> {
    let records = load_recent_records(conn, space_id)?;
    let totals = load_token_totals(conn, space_id)?;
    let (month_start, month_end, timezone) = local_month_bounds();
    let month_cost = month_reported_cost(conn, space_id, &month_start, &month_end)?;
    let monthly_subscription_cents: i64 = conn.query_row(
        "SELECT COALESCE(SUM(monthly_fee_cents), 0) FROM provider_accounts WHERE billing_space_id = ?1",
        params![space_id],
        |r| r.get(0),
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
        space_id: space_id.to_string(),
        total_input_tokens: totals.0,
        total_output_tokens: totals.1,
        total_cache_read_tokens: totals.2,
        total_cache_write_tokens: totals.3,
        total_reported_cost_nanousd: totals.4,
        monthly_subscription_cents,
        month_reported_cost_nanousd: month_cost,
        cost_partial: totals.5,
        active_runs: active_runs as usize,
        as_of: Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        timezone,
        month_start,
        month_end,
        active_agents,
        waiting_agents,
        records,
    })
}

fn load_recent_records(conn: &Connection, space_id: &str) -> Result<Vec<UsageRecord>> {
    let mut stmt = conn.prepare(
        "SELECT dedupe_key, space_id, agent_id, thread_id, run_id, provider, account_alias, served_model,
                input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, cost_nanousd, cost_provenance, created_at
         FROM usage_records WHERE space_id = ?1 ORDER BY created_at DESC LIMIT 200",
    )?;
    let rows = stmt.query_map(params![space_id], |row| {
        Ok(UsageRecord {
            dedupe_key: row.get(0)?,
            space_id: row.get(1)?,
            agent_id: row.get(2)?,
            thread_id: row.get(3)?,
            run_id: row.get(4)?,
            provider: row.get(5)?,
            account_alias: row.get(6)?,
            served_model: row.get(7)?,
            input_tokens: row.get::<_, i64>(8)? as u64,
            output_tokens: row.get::<_, i64>(9)? as u64,
            cache_read_tokens: row.get::<_, i64>(10)? as u64,
            cache_write_tokens: row.get::<_, i64>(11)? as u64,
            cost_nanousd: row.get(12)?,
            cost_provenance: row.get(13)?,
            created_at: row.get(14)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

fn load_token_totals(conn: &Connection, space_id: &str) -> Result<(u64, u64, u64, u64, i64, bool)> {
    let (input, output, cache_read, cache_write, cost, unknown): (i64, i64, i64, i64, i64, i64) =
        conn.query_row(
            "SELECT COALESCE(SUM(input_tokens), 0), COALESCE(SUM(output_tokens), 0),
                    COALESCE(SUM(cache_read_tokens), 0), COALESCE(SUM(cache_write_tokens), 0),
                    COALESCE(SUM(CASE WHEN cost_provenance = 'reported' THEN COALESCE(cost_nanousd, 0) ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN cost_provenance != 'reported' OR cost_nanousd IS NULL THEN 1 ELSE 0 END), 0)
             FROM usage_records WHERE space_id = ?1",
            params![space_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )?;
    Ok((
        input as u64,
        output as u64,
        cache_read as u64,
        cache_write as u64,
        cost,
        unknown > 0,
    ))
}

fn month_reported_cost(
    conn: &Connection,
    space_id: &str,
    month_start: &str,
    month_end: &str,
) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(SUM(CASE WHEN cost_provenance = 'reported' THEN COALESCE(cost_nanousd, 0) ELSE 0 END), 0)
         FROM usage_records WHERE space_id = ?1 AND created_at >= ?2 AND created_at < ?3",
        params![space_id, month_start, month_end],
        |r| r.get(0),
    )?)
}

fn local_month_bounds() -> (String, String, String) {
    let now = Local::now();
    let start_naive = now
        .date_naive()
        .with_day(1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap();
    let start = Local
        .from_local_datetime(&start_naive)
        .single()
        .unwrap_or(now);
    let next = if start.month() == 12 {
        Local
            .with_ymd_and_hms(start.year() + 1, 1, 1, 0, 0, 0)
            .single()
            .unwrap_or(start)
    } else {
        Local
            .with_ymd_and_hms(start.year(), start.month() + 1, 1, 0, 0, 0)
            .single()
            .unwrap_or(start)
    };
    (
        start
            .with_timezone(&Utc)
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        next.with_timezone(&Utc)
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        now.offset().to_string(),
    )
}

fn load_active_agents(conn: &Connection, space_id: &str) -> Result<Vec<OverviewAgentActivity>> {
    let mut stmt = conn.prepare(
        "SELECT r.agent_id, r.thread_id, r.id, r.status, r.started_at, COALESCE(m.text, '')
         FROM runs r
         LEFT JOIN messages m ON m.id = r.user_message_id
         WHERE r.space_id = ?1 AND r.status IN ('queued', 'running', 'starting')
         ORDER BY r.created_at ASC",
    )?;
    let rows = stmt.query_map(params![space_id], |row| {
        let raw_agent: String = row.get(0)?;
        let task: String = row.get(5)?;
        Ok(OverviewAgentActivity {
            agent_id: portable_agent_id(space_id, &raw_agent),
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
    space_id: &str,
    active: &[OverviewAgentActivity],
) -> Result<Vec<OverviewAgentActivity>> {
    let mut stmt = conn.prepare(
        "SELECT COALESCE(parent_agent_id, dispatcher_agent_id), COALESCE(parent_thread_id, ''), id, status, created_at, COALESCE(title, 'Plan')
         FROM plan_runs
         WHERE space_id = ?1 AND status IN ('queued', 'running')",
    )?;
    let active_ids: Vec<&str> = active.iter().map(|a| a.agent_id.as_str()).collect();
    let rows = stmt.query_map(params![space_id], |row| {
        let raw_agent: String = row.get(0)?;
        Ok(OverviewAgentActivity {
            agent_id: portable_agent_id(space_id, &raw_agent),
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
        if active_ids.iter().any(|id| *id == item.agent_id) {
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
    let trimmed = text.trim();
    if trimmed.chars().count() <= 80 {
        return trimmed.to_string();
    }
    format!("{}…", trimmed.chars().take(80).collect::<String>())
}
