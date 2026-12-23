use anyhow::Result;
use chrono::{Datelike, Local, TimeZone, Utc};
use rusqlite::{Connection, params};

use crate::types::{
    API_VERSION, AccountUsage, AgentId, OverviewAgentActivity, SpaceId, SpaceUsageSummaryResponse,
};

pub fn load_space_usage_summary(
    conn: &Connection,
    space_id: &SpaceId,
) -> Result<SpaceUsageSummaryResponse> {
    let month_start = local_month_start();
    let active_agents = load_active_agents(conn, space_id)?;
    let waiting_agents = load_waiting_agents(conn, space_id, &active_agents)?;
    Ok(SpaceUsageSummaryResponse {
        v: API_VERSION,
        space_id: space_id.clone(),
        accounts: load_account_usage(conn, space_id, &month_start)?,
        limits: super::limits::load_limits(conn)?,
        month_start,
        active_agents,
        waiting_agents,
    })
}

fn load_account_usage(
    conn: &Connection,
    space_id: &SpaceId,
    month_start: &str,
) -> Result<Vec<AccountUsage>> {
    let mut stmt = conn.prepare(
        "SELECT provider, account_alias, COUNT(DISTINCT run_id), SUM(cost_nanousd),
                COUNT(DISTINCT CASE WHEN cost_nanousd IS NULL THEN run_id END)
         FROM usage_records WHERE space_id = ?1 AND created_at >= ?2
         GROUP BY provider, account_alias ORDER BY provider, account_alias",
    )?;
    let rows = stmt.query_map(params![space_id, month_start], |row| {
        Ok(AccountUsage {
            provider: row.get(0)?,
            alias: row.get(1)?,
            turns: row.get::<_, i64>(2)? as u64,
            cost_nanousd: row.get(3)?,
            turns_without_cost: row.get::<_, i64>(4)? as u64,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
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
    // The agents whose chat gave a teammate a turn that has not ended.
    let mut stmt = conn.prepare(
        "SELECT p.agent_id, p.id, r.id, r.status, r.created_at, t.title
         FROM runs r
         JOIN threads p ON p.id = r.parent_thread_id
         JOIN threads t ON t.id = r.thread_id
         WHERE r.space_id = ?1 AND r.outcome IS NULL
         ORDER BY r.created_at ASC, r.rowid ASC",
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
