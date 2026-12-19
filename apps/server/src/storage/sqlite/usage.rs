use anyhow::Result;
use rusqlite::params;

use super::SqliteStore;
use crate::storage::traits::UsageStore;
use crate::types::{API_VERSION, SpaceUsageSummaryResponse, UsageRecord};

impl SqliteStore {
    pub fn record_usage_deduped(&self, rec: &UsageRecord) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let inserted = conn.execute(
            "INSERT OR IGNORE INTO usage_records
                (dedupe_key, space_id, agent_id, thread_id, run_id, provider, account_alias, served_model,
                 input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, cost_nanousd, cost_provenance, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                rec.dedupe_key,
                rec.space_id,
                rec.agent_id,
                rec.thread_id,
                rec.run_id,
                rec.provider,
                rec.account_alias,
                rec.served_model,
                rec.input_tokens as i64,
                rec.output_tokens as i64,
                rec.cache_read_tokens as i64,
                rec.cache_write_tokens as i64,
                rec.cost_nanousd,
                rec.cost_provenance,
                rec.created_at
            ],
        )?;
        Ok(inserted > 0)
    }

    pub fn get_space_usage_summary(&self, space_id: &str) -> Result<SpaceUsageSummaryResponse> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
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
        let records = rows.collect::<std::result::Result<Vec<_>, _>>()?;

        let (total_in, total_out, total_cost): (i64, i64, i64) = conn.query_row(
            "SELECT COALESCE(SUM(input_tokens), 0), COALESCE(SUM(output_tokens), 0),
                    COALESCE(SUM(CASE WHEN cost_provenance = 'reported' THEN COALESCE(cost_nanousd, 0) ELSE 0 END), 0)
             FROM usage_records WHERE space_id = ?1",
            params![space_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;

        let monthly_subscription_cents: i64 = conn.query_row(
            "SELECT COALESCE(SUM(monthly_fee_cents), 0) FROM provider_accounts WHERE billing_space_id = ?1",
            params![space_id],
            |r| r.get(0),
        )?;

        let active_runs: i64 = conn.query_row(
            "SELECT COUNT(*) FROM runs WHERE space_id = ?1 AND status IN ('queued', 'running')",
            params![space_id],
            |r| r.get(0),
        )?;

        Ok(SpaceUsageSummaryResponse {
            v: API_VERSION,
            space_id: space_id.to_string(),
            total_input_tokens: total_in as u64,
            total_output_tokens: total_out as u64,
            total_reported_cost_nanousd: total_cost,
            monthly_subscription_cents,
            active_runs: active_runs as usize,
            records,
        })
    }
}


impl UsageStore for SqliteStore {
    fn record_usage_deduped(&self, rec: &UsageRecord) -> Result<bool> {
        SqliteStore::record_usage_deduped(self, rec)
    }

    fn get_space_usage_summary(&self, space_id: &str) -> Result<SpaceUsageSummaryResponse> {
        SqliteStore::get_space_usage_summary(self, space_id)
    }
}

