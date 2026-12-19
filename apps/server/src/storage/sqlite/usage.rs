use anyhow::Result;
use rusqlite::params;

use super::SqliteStore;
use crate::storage::traits::UsageStore;
use crate::types::{SpaceUsageSummaryResponse, UsageRecord};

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
        super::usage_summary::load_space_usage_summary(&conn, space_id)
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
