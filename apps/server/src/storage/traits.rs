//! Backend-agnostic persistence contracts for Polvo v2.
//!
//! All domain operations live behind these traits so the current SQLite backend
//! (`storage::sqlite::SqliteStore`) can be replaced with PostgreSQL (or another
//! relational backend) in the future without touching HTTP handlers, runtime
//! orchestration, or domain logic.
//!
//! Note: No SQLite (`rusqlite`) types may appear in this module.

use anyhow::Result;

use crate::types::{
    CancelAck, EventEnvelope, NewProposal, ProposalNotice, ProposalRecord, ProposalState,
    ProviderAccountInfo, RunError, RunOutcome, SendAck, ServiceCredentialInfo, SpaceGitAuthInfo,
    SpaceInfo, SpaceRecord, SpaceUsageSummaryResponse, ThreadInfo, ThreadSnapshot, UsageRecord,
};

/// Identifies which persistence backend is currently active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageBackend {
    Sqlite,
}

#[derive(Debug)]
pub enum StorageError {
    ThreadNotFound,
    RunNotFound,
    RequestConflict,
    RunActive { run_id: String },
    Other(anyhow::Error),
}

impl From<anyhow::Error> for StorageError {
    fn from(value: anyhow::Error) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug)]
pub struct EnqueueSendResult {
    pub ack: SendAck,
    pub events: Vec<EventEnvelope>,
    pub replayed: bool,
    pub project_dir: String,
    pub readonly_dir: String,
    pub agent_id: String,
    pub native_session_id: Option<String>,
}

#[derive(Debug)]
pub struct CancelCommandResult {
    pub ack: CancelAck,
    pub replayed: bool,
}

#[derive(Debug)]
pub enum EventsReplay {
    Events(Vec<EventEnvelope>),
    Reset { reason: String, current_cursor: i64 },
}

/// Space registry, agent roster sync, and local project path bindings.
pub trait SpaceStore: Send + Sync {
    fn upsert_dev_space(
        &self,
        name: &str,
        project_dir: &str,
        readonly_dir: &str,
    ) -> Result<(SpaceInfo, String)>;

    fn list_spaces(&self) -> Result<Vec<SpaceInfo>>;

    fn get_space(&self, space_id: &str) -> Result<Option<SpaceRecord>>;

    fn register_or_open_space(
        &self,
        root_path: &str,
        portable_id: &str,
        name: &str,
        main_agent_id: &str,
        default_model: &str,
    ) -> Result<(SpaceRecord, bool)>;

    fn update_space_meta(
        &self,
        space_id: &str,
        name: &str,
        main_agent_id: &str,
        default_model: &str,
    ) -> Result<()>;

    fn sync_space_agents(&self, space_id: &str, agents: &[(String, String)]) -> Result<()>;

    fn upsert_project_binding(
        &self,
        space_id: &str,
        project_id: &str,
        alias: &str,
        local_path: &str,
        kind: &str,
    ) -> Result<()>;

    fn list_project_bindings(
        &self,
        space_id: &str,
    ) -> Result<Vec<(String, String, String, String)>>;

    fn delete_project_binding(&self, space_id: &str, project_id: &str) -> Result<bool>;

    fn get_agent_profile_id(&self, space_id: &str, agent_id: &str) -> Result<Option<String>>;

    fn list_profile_links(
        &self,
        profile_id: &str,
    ) -> Result<Vec<crate::storage::sqlite::profiles::AgentLink>>;

    fn list_space_agent_links(
        &self,
        space_id: &str,
    ) -> Result<Vec<crate::storage::sqlite::profiles::AgentLink>>;

    fn create_agent_profile(&self, display_name: &str) -> Result<String>;

    fn link_space_agent(
        &self,
        space_id: &str,
        agent_id: &str,
        profile_id: &str,
        revision: &str,
    ) -> Result<()>;

    fn unlink_space_agent(&self, space_id: &str, agent_id: &str) -> Result<()>;

    fn update_link_revision(&self, space_id: &str, agent_id: &str, revision: &str) -> Result<()>;
}

/// Threads, runs, messages, ordered space event log, and crash recovery.
pub trait ThreadRunStore: Send + Sync {
    fn mark_interrupted_on_startup(&self) -> Result<Vec<EventEnvelope>>;

    fn get_thread_snapshot(
        &self,
        space_id: &str,
        thread_id: &str,
    ) -> std::result::Result<ThreadSnapshot, StorageError>;

    fn create_thread(&self, space_id: &str, agent_id: &str, title: &str) -> Result<ThreadInfo>;

    fn list_threads(&self, space_id: &str) -> Result<Vec<ThreadInfo>>;

    fn enqueue_send(
        &self,
        space_id: &str,
        caller_id: &str,
        request_id: &str,
        thread_id: &str,
        text: &str,
        payload_hash: &str,
    ) -> std::result::Result<EnqueueSendResult, StorageError>;

    fn record_cancel(
        &self,
        space_id: &str,
        caller_id: &str,
        request_id: &str,
        run_id: &str,
        payload_hash: &str,
    ) -> std::result::Result<CancelCommandResult, StorageError>;

    fn record_run_started(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: &str,
    ) -> Result<Option<EventEnvelope>>;

    fn record_assistant_message_created(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: &str,
        message_id: &str,
        role: &str,
        text: &str,
    ) -> Result<EventEnvelope>;

    fn record_message_delta(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: &str,
        message_id: &str,
        text: &str,
    ) -> Result<EventEnvelope>;

    fn record_message_completed(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: &str,
        message_id: &str,
        text: &str,
    ) -> Result<EventEnvelope>;

    fn record_simple_event(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: Option<&str>,
        kind: &str,
        data: &serde_json::Value,
    ) -> Result<EventEnvelope>;

    fn record_run_usage(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: &str,
        input_tokens: u64,
        output_tokens: u64,
    ) -> Result<EventEnvelope>;

    fn update_native_session_id(
        &self,
        space_id: &str,
        thread_id: &str,
        native_session_id: &str,
    ) -> Result<()>;

    fn record_run_finished(
        &self,
        space_id: &str,
        thread_id: &str,
        run_id: &str,
        outcome: RunOutcome,
        error: Option<RunError>,
    ) -> Result<Option<EventEnvelope>>;

    fn set_min_cursor_for_test(&self, space_id: &str, min_cursor: i64) -> Result<()>;

    fn get_events_after(&self, space_id: &str, after_cursor: i64) -> Result<EventsReplay>;
}

/// Browser pairing session persistence.
pub trait AuthStore: Send + Sync {
    fn create_auth_session(&self, token_hash: &str, principal: &str) -> Result<()>;

    fn lookup_auth_session(&self, token_hash: &str) -> Result<Option<String>>;
}

/// Encrypted provider accounts, space service credentials, and space Git auth.
pub trait CredentialStore: Send + Sync {
    #[allow(clippy::too_many_arguments)]
    fn upsert_provider_account(
        &self,
        provider: &str,
        alias: &str,
        encrypted_secret: &str,
        billing_space_id: Option<&str>,
        monthly_fee_cents: i64,
        currency: &str,
        billing_month: Option<&str>,
    ) -> Result<ProviderAccountInfo>;

    fn list_provider_accounts(&self) -> Result<Vec<ProviderAccountInfo>>;

    fn delete_provider_account(&self, id: &str) -> Result<bool>;

    /// Resolve an encrypted provider account secret by optional alias (or first available account).
    fn get_provider_account_secret(
        &self,
        alias: Option<&str>,
    ) -> Result<Option<(String, String, String)>>;

    fn upsert_service_credential(
        &self,
        space_id: &str,
        alias: &str,
        upstream_origin: &str,
        scheme: &str,
        header_name: &str,
        encrypted_secret: &str,
    ) -> Result<ServiceCredentialInfo>;

    fn list_service_credentials(&self, space_id: &str) -> Result<Vec<ServiceCredentialInfo>>;

    fn delete_service_credential(&self, space_id: &str, id: &str) -> Result<Option<String>>;

    /// Return `(alias, upstream_origin, scheme, header_name, encrypted_secret)` for broker minting.
    fn list_service_credential_secrets(
        &self,
        space_id: &str,
    ) -> Result<Vec<(String, String, String, String, String)>>;

    fn upsert_space_git_auth(
        &self,
        space_id: &str,
        provider_host: &str,
        username: &str,
        encrypted_token: &str,
    ) -> Result<SpaceGitAuthInfo>;

    fn get_space_git_auth(&self, space_id: &str) -> Result<SpaceGitAuthInfo>;

    fn delete_space_git_auth(&self, space_id: &str) -> Result<bool>;

    /// Return `(provider_host, username, encrypted_token)` for sandbox Git credential helper setup.
    fn get_space_git_auth_secret(&self, space_id: &str)
    -> Result<Option<(String, String, String)>>;
}

/// Billing-deduplicated token & cost usage persistence.
pub trait UsageStore: Send + Sync {
    fn record_usage_deduped(&self, rec: &UsageRecord) -> Result<bool>;

    fn get_space_usage_summary(&self, space_id: &str) -> Result<SpaceUsageSummaryResponse>;
}

/// Identity/config proposals persisted outside Git.
pub trait ProposalStore: Send + Sync {
    fn insert_proposal(&self, proposal: &NewProposal) -> Result<ProposalRecord>;

    fn get_proposal(&self, space_id: &str, proposal_id: &str) -> Result<Option<ProposalRecord>>;

    fn list_proposals(
        &self,
        space_id: &str,
        state: Option<ProposalState>,
        thread_id: Option<&str>,
    ) -> Result<Vec<ProposalRecord>>;

    fn find_pending_by_hash(
        &self,
        space_id: &str,
        agent_id: &str,
        content_hash: &str,
    ) -> Result<Option<ProposalRecord>>;

    fn supersede_pending_for_paths(
        &self,
        space_id: &str,
        agent_id: &str,
        paths: &[String],
        except_id: Option<&str>,
    ) -> Result<Vec<ProposalRecord>>;

    fn update_proposal_state(
        &self,
        space_id: &str,
        proposal_id: &str,
        state: ProposalState,
        steer_feedback: Option<&str>,
    ) -> Result<ProposalRecord>;

    fn insert_proposal_notice(
        &self,
        space_id: &str,
        agent_id: &str,
        thread_id: Option<&str>,
        proposal_id: &str,
        decision: &str,
        feedback: Option<&str>,
    ) -> Result<()>;

    fn list_undelivered_proposal_notices(
        &self,
        space_id: &str,
        agent_id: &str,
    ) -> Result<Vec<ProposalNotice>>;

    fn mark_proposal_notices_delivered(&self, ids: &[String]) -> Result<()>;
}

/// Combined operational store contract implemented by concrete database backends
/// (`SqliteStore` today; future `PostgresStore` implements this same trait).
pub trait PolvoStore:
    SpaceStore
    + ThreadRunStore
    + AuthStore
    + CredentialStore
    + UsageStore
    + ProposalStore
    + crate::storage::PlanStore
    + crate::storage::GitStore
    + Send
    + Sync
{
    fn backend(&self) -> StorageBackend;
}
