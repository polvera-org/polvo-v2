//! Backend-agnostic operational storage facade.
//!
//! Callers interact exclusively with [`Storage`] or the repository traits in
//! [`traits`]. Concrete database drivers (`sqlite` today, `postgres` in the
//! future) stay encapsulated inside their own submodule and migration folder.

pub mod git_traits;
pub mod plan_traits;
pub mod sqlite;
pub mod traits;

use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use sha2::{Digest, Sha256};

use crate::types::{
    EventEnvelope, ProviderAccountInfo, RunError, RunOutcome, ServiceCredentialInfo,
    SpaceGitAuthInfo, SpaceInfo, SpaceRecord, SpaceUsageSummaryResponse, ThreadInfo,
    ThreadSnapshot, UsageRecord,
};

pub use git_traits::{GitCheckoutRecord, GitDeferredRecord, GitLeaseRecord, GitStore};
pub use plan_traits::{PlanStore, StoredReviseResult};
pub use sqlite::SqliteStore;
pub use traits::{
    AuthStore, CancelCommandResult, CredentialStore, EnqueueSendResult, EventsReplay, PolvoStore,
    ProposalStore, SpaceStore, StorageBackend, StorageError, ThreadRunStore, UsageStore,
};

/// Cloneable, backend-agnostic handle to Polvo's operational store.
#[derive(Clone)]
pub struct Storage {
    inner: Arc<dyn PolvoStore>,
}

impl Storage {
    /// Wrap any concrete [`PolvoStore`] implementation (SQLite, future Postgres, or test double).
    pub fn from_store(store: Arc<dyn PolvoStore>) -> Self {
        Self { inner: store }
    }

    /// Open the default local SQLite operational database at `db_path`.
    pub fn open(db_path: &Path) -> Result<Self> {
        Ok(Self::from_store(Arc::new(SqliteStore::open(db_path)?)))
    }

    /// Open an in-memory SQLite operational database (primarily for tests).
    pub fn open_in_memory() -> Result<Self> {
        Ok(Self::from_store(Arc::new(SqliteStore::open_in_memory()?)))
    }

    pub fn backend(&self) -> StorageBackend {
        self.inner.backend()
    }

    pub fn store(&self) -> &(dyn PolvoStore + '_) {
        self.inner.as_ref()
    }

    // ---- Thread & Run operations ----

    pub fn mark_interrupted_on_startup(&self) -> Result<Vec<EventEnvelope>> {
        self.inner.mark_interrupted_on_startup()
    }

    pub fn get_thread_snapshot(
        &self,
        space_id: &str,
        thread_id: &str,
    ) -> std::result::Result<ThreadSnapshot, StorageError> {
        self.inner.get_thread_snapshot(space_id, thread_id)
    }

    pub fn create_thread(&self, space_id: &str, agent_id: &str, title: &str) -> Result<ThreadInfo> {
        self.inner.create_thread(space_id, agent_id, title)
    }

    pub fn list_threads(&self, space_id: &str) -> Result<Vec<ThreadInfo>> {
        self.inner.list_threads(space_id)
    }

    pub fn enqueue_send(
        &self,
        space_id: &str,
        caller_id: &str,
        request_id: &str,
        thread_id: &str,
        text: &str,
        payload_hash: &str,
    ) -> std::result::Result<EnqueueSendResult, StorageError> {
        self.inner.enqueue_send(
            space_id,
            caller_id,
            request_id,
            thread_id,
            text,
            payload_hash,
        )
    }

    pub fn record_cancel(
        &self,
        space_id: &str,
        caller_id: &str,
        request_id: &str,
        run_id: &str,
        payload_hash: &str,
    ) -> std::result::Result<CancelCommandResult, StorageError> {
        self.inner
            .record_cancel(space_id, caller_id, request_id, run_id, payload_hash)
    }

    pub fn record_run_started(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: &str,
    ) -> Result<Option<EventEnvelope>> {
        self.inner.record_run_started(space_id, thread_id, run_id)
    }

    pub fn record_assistant_message_created(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: &str,
        message_id: &str,
        role: &str,
        text: &str,
    ) -> Result<EventEnvelope> {
        self.inner
            .record_assistant_message_created(space_id, thread_id, run_id, message_id, role, text)
    }

    pub fn record_message_delta(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: &str,
        message_id: &str,
        text: &str,
    ) -> Result<EventEnvelope> {
        self.inner
            .record_message_delta(space_id, thread_id, run_id, message_id, text)
    }

    pub fn record_message_completed(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: &str,
        message_id: &str,
        text: &str,
    ) -> Result<EventEnvelope> {
        self.inner
            .record_message_completed(space_id, thread_id, run_id, message_id, text)
    }

    pub fn record_simple_event(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: Option<&str>,
        kind: &str,
        data: &serde_json::Value,
    ) -> Result<EventEnvelope> {
        self.inner
            .record_simple_event(space_id, thread_id, run_id, kind, data)
    }

    pub fn record_run_usage(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: &str,
        input_tokens: u64,
        output_tokens: u64,
    ) -> Result<EventEnvelope> {
        self.inner
            .record_run_usage(space_id, thread_id, run_id, input_tokens, output_tokens)
    }

    pub fn update_native_session_id(
        &self,
        space_id: &str,
        thread_id: &str,
        native_session_id: &str,
    ) -> Result<()> {
        self.inner
            .update_native_session_id(space_id, thread_id, native_session_id)
    }

    pub fn clear_agent_native_sessions(&self, space_id: &str, agent_id: &str) -> Result<()> {
        for thread in self.list_threads(space_id)? {
            if thread.agent_id == agent_id {
                self.update_native_session_id(space_id, &thread.id, "")?;
            }
        }
        Ok(())
    }

    pub fn record_run_finished(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: &str,
        outcome: RunOutcome,
        error: Option<RunError>,
    ) -> Result<Option<EventEnvelope>> {
        self.inner
            .record_run_finished(space_id, thread_id, run_id, outcome, error)
    }

    pub fn set_min_cursor_for_test(&self, space_id: &str, min_cursor: i64) -> Result<()> {
        self.inner.set_min_cursor_for_test(space_id, min_cursor)
    }

    pub fn get_events_after(&self, space_id: &str, after_cursor: i64) -> Result<EventsReplay> {
        self.inner.get_events_after(space_id, after_cursor)
    }

    // ---- Space & Project Binding operations ----

    pub fn upsert_dev_space(
        &self,
        name: &str,
        project_dir: &str,
        readonly_dir: &str,
    ) -> Result<(SpaceInfo, String)> {
        self.inner.upsert_dev_space(name, project_dir, readonly_dir)
    }

    pub fn list_spaces(&self) -> Result<Vec<SpaceInfo>> {
        self.inner.list_spaces()
    }

    pub fn get_space(&self, space_id: &str) -> Result<Option<SpaceRecord>> {
        self.inner.get_space(space_id)
    }

    pub fn register_or_open_space(
        &self,
        root_path: &str,
        portable_id: &str,
        name: &str,
        main_agent_id: &str,
        default_model: &str,
    ) -> Result<(SpaceRecord, bool)> {
        self.inner.register_or_open_space(
            root_path,
            portable_id,
            name,
            main_agent_id,
            default_model,
        )
    }

    pub fn update_space_meta(
        &self,
        space_id: &str,
        name: &str,
        main_agent_id: &str,
        default_model: &str,
    ) -> Result<()> {
        self.inner
            .update_space_meta(space_id, name, main_agent_id, default_model)
    }

    pub fn sync_space_agents(&self, space_id: &str, agents: &[(String, String)]) -> Result<()> {
        self.inner.sync_space_agents(space_id, agents)
    }

    pub fn upsert_project_binding(
        &self,
        space_id: &str,
        project_id: &str,
        alias: &str,
        local_path: &str,
        kind: &str,
    ) -> Result<()> {
        self.inner
            .upsert_project_binding(space_id, project_id, alias, local_path, kind)
    }

    pub fn list_project_bindings(
        &self,
        space_id: &str,
    ) -> Result<Vec<(String, String, String, String)>> {
        self.inner.list_project_bindings(space_id)
    }

    pub fn delete_project_binding(&self, space_id: &str, project_id: &str) -> Result<bool> {
        self.inner.delete_project_binding(space_id, project_id)
    }

    pub fn get_agent_profile_id(&self, space_id: &str, agent_id: &str) -> Result<Option<String>> {
        self.inner.get_agent_profile_id(space_id, agent_id)
    }

    pub fn list_profile_links(
        &self,
        profile_id: &str,
    ) -> Result<Vec<crate::storage::sqlite::profiles::AgentLink>> {
        self.inner.list_profile_links(profile_id)
    }

    pub fn list_space_agent_links(
        &self,
        space_id: &str,
    ) -> Result<Vec<crate::storage::sqlite::profiles::AgentLink>> {
        self.inner.list_space_agent_links(space_id)
    }

    pub fn create_agent_profile(&self, display_name: &str) -> Result<String> {
        self.inner.create_agent_profile(display_name)
    }

    pub fn link_space_agent(
        &self,
        space_id: &str,
        agent_id: &str,
        profile_id: &str,
        revision: &str,
    ) -> Result<()> {
        self.inner
            .link_space_agent(space_id, agent_id, profile_id, revision)
    }

    pub fn unlink_space_agent(&self, space_id: &str, agent_id: &str) -> Result<()> {
        self.inner.unlink_space_agent(space_id, agent_id)
    }

    pub fn update_link_revision(
        &self,
        space_id: &str,
        agent_id: &str,
        revision: &str,
    ) -> Result<()> {
        self.inner
            .update_link_revision(space_id, agent_id, revision)
    }

    // ---- Auth operations ----

    pub fn create_auth_session(&self, token_hash: &str, principal: &str) -> Result<()> {
        self.inner.create_auth_session(token_hash, principal)
    }

    pub fn lookup_auth_session(&self, token_hash: &str) -> Result<Option<String>> {
        self.inner.lookup_auth_session(token_hash)
    }

    // ---- Credential & Git Auth operations ----

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_provider_account(
        &self,
        provider: &str,
        alias: &str,
        encrypted_secret: &str,
        billing_space_id: Option<&str>,
        monthly_fee_cents: i64,
        currency: &str,
        billing_month: Option<&str>,
    ) -> Result<ProviderAccountInfo> {
        self.inner.upsert_provider_account(
            provider,
            alias,
            encrypted_secret,
            billing_space_id,
            monthly_fee_cents,
            currency,
            billing_month,
        )
    }

    pub fn list_provider_accounts(&self) -> Result<Vec<ProviderAccountInfo>> {
        self.inner.list_provider_accounts()
    }

    pub fn delete_provider_account(&self, id: &str) -> Result<bool> {
        self.inner.delete_provider_account(id)
    }

    pub fn get_provider_account_secret(
        &self,
        alias: Option<&str>,
    ) -> Result<Option<(String, String, String)>> {
        self.inner.get_provider_account_secret(alias)
    }

    pub fn upsert_service_credential(
        &self,
        space_id: &str,
        alias: &str,
        upstream_origin: &str,
        scheme: &str,
        header_name: &str,
        encrypted_secret: &str,
    ) -> Result<ServiceCredentialInfo> {
        self.inner.upsert_service_credential(
            space_id,
            alias,
            upstream_origin,
            scheme,
            header_name,
            encrypted_secret,
        )
    }

    pub fn list_service_credentials(&self, space_id: &str) -> Result<Vec<ServiceCredentialInfo>> {
        self.inner.list_service_credentials(space_id)
    }

    pub fn delete_service_credential(&self, space_id: &str, id: &str) -> Result<Option<String>> {
        self.inner.delete_service_credential(space_id, id)
    }

    pub fn list_service_credential_secrets(
        &self,
        space_id: &str,
    ) -> Result<Vec<(String, String, String, String, String)>> {
        self.inner.list_service_credential_secrets(space_id)
    }

    pub fn upsert_space_git_auth(
        &self,
        space_id: &str,
        provider_host: &str,
        username: &str,
        encrypted_token: &str,
    ) -> Result<SpaceGitAuthInfo> {
        self.inner
            .upsert_space_git_auth(space_id, provider_host, username, encrypted_token)
    }

    pub fn get_space_git_auth(&self, space_id: &str) -> Result<SpaceGitAuthInfo> {
        self.inner.get_space_git_auth(space_id)
    }

    pub fn delete_space_git_auth(&self, space_id: &str) -> Result<bool> {
        self.inner.delete_space_git_auth(space_id)
    }

    pub fn get_space_git_auth_secret(
        &self,
        space_id: &str,
    ) -> Result<Option<(String, String, String)>> {
        self.inner.get_space_git_auth_secret(space_id)
    }

    // ---- Usage operations ----

    pub fn record_usage_deduped(&self, rec: &UsageRecord) -> Result<bool> {
        self.inner.record_usage_deduped(rec)
    }

    pub fn get_space_usage_summary(&self, space_id: &str) -> Result<SpaceUsageSummaryResponse> {
        self.inner.get_space_usage_summary(space_id)
    }
}

pub fn payload_hash(value: &impl serde::Serialize) -> String {
    let bytes = serde_json::to_vec(value).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    hex::encode(hasher.finalize())
}
