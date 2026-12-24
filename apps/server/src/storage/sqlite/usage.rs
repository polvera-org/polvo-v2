use anyhow::Result;
use rusqlite::params;

use super::Storage;
use crate::types::{OverviewAgentActivity, SpaceId, SpaceUsageSummaryResponse, UsageRecord};

impl Storage {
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

    pub fn get_space_usage_summary(&self, space_id: &SpaceId) -> Result<SpaceUsageSummaryResponse> {
        let conn = self.reads.lock().expect("sqlite mutex poisoned");
        super::usage_summary::load_space_usage_summary(&conn, space_id)
    }

    /// The runs that have not ended, as an agent may read about them. Text that came from outside
    /// Polvo never enters the prompt of another chat: a run in a chat that holds such text is
    /// named by its service, whoever wrote the message that started it.
    pub fn active_agents(&self, space_id: &SpaceId) -> Result<Vec<OverviewAgentActivity>> {
        let mut active = {
            let conn = self.reads.lock().expect("sqlite mutex poisoned");
            super::usage_summary::load_active_agents(&conn, space_id)?
        };
        for run in &mut active {
            if let Some(service) = self.outside_service(space_id, &run.thread_id)? {
                run.task = format!("a conversation from {service}");
            }
        }
        Ok(active)
    }
}
