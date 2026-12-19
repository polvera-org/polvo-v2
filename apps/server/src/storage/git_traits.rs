//! Durable Git writer coordination. No SQLite types belong here.

use anyhow::Result;

/// One exclusive or isolated writer claim on a canonical project path.
#[derive(Debug, Clone)]
pub struct GitLeaseRecord {
    pub id: String,
    pub canonical_path: String,
    pub owner_kind: String,
    pub owner_id: String,
    pub space_id: Option<String>,
    pub run_id: Option<String>,
    pub mode: String,
    pub checkout_path: String,
    pub base_commit: Option<String>,
    pub target_branch: Option<String>,
    pub outstanding_json: String,
    pub state: String,
    pub created_at: String,
    pub released_at: Option<String>,
}

/// Short-lived isolated checkout created for a concurrent writer.
#[derive(Debug, Clone)]
pub struct GitCheckoutRecord {
    pub id: String,
    pub lease_id: String,
    pub canonical_path: String,
    pub checkout_path: String,
    pub branch: String,
    pub base_commit: String,
    pub target_branch: String,
    pub owner_id: String,
    pub outstanding_json: String,
    pub state: String,
    pub result_commit: Option<String>,
    pub remote_status: Option<String>,
    pub verification: Option<String>,
    pub published: bool,
    pub created_at: String,
    pub cleaned_at: Option<String>,
}

/// A writer or turn waiting because leases could not be claimed together.
#[derive(Debug, Clone)]
pub struct GitDeferredRecord {
    pub id: String,
    pub space_id: String,
    pub owner_kind: String,
    pub owner_id: String,
    pub run_id: Option<String>,
    pub thread_id: Option<String>,
    pub agent_id: Option<String>,
    pub text: Option<String>,
    pub native_session_id: Option<String>,
    pub readonly_dir: Option<String>,
    pub paths_json: String,
    pub reason: String,
    pub created_at: String,
}

/// Persistence for Git leases, isolated checkouts, and deferred writer turns.
pub trait GitStore: Send + Sync {
    fn insert_git_leases(&self, leases: &[GitLeaseRecord]) -> Result<bool>;

    fn list_held_git_leases(&self, canonical_path: &str) -> Result<Vec<GitLeaseRecord>>;

    fn list_all_held_git_leases(&self) -> Result<Vec<GitLeaseRecord>>;

    fn list_git_leases_by_owner(&self, owner_id: &str) -> Result<Vec<GitLeaseRecord>>;

    fn list_git_leases_by_run(&self, run_id: &str) -> Result<Vec<GitLeaseRecord>>;

    fn update_git_lease_state(
        &self,
        lease_id: &str,
        state: &str,
        outstanding_json: Option<&str>,
    ) -> Result<()>;

    fn insert_git_checkout(&self, checkout: &GitCheckoutRecord) -> Result<()>;

    fn update_git_checkout(&self, checkout: &GitCheckoutRecord) -> Result<()>;

    fn get_git_checkout(&self, checkout_id: &str) -> Result<Option<GitCheckoutRecord>>;

    fn list_git_checkouts(&self, canonical_path: &str) -> Result<Vec<GitCheckoutRecord>>;

    fn list_open_git_checkouts(&self) -> Result<Vec<GitCheckoutRecord>>;

    fn insert_git_deferred(&self, deferred: &GitDeferredRecord) -> Result<()>;

    fn list_git_deferred(&self, space_id: Option<&str>) -> Result<Vec<GitDeferredRecord>>;

    fn delete_git_deferred(&self, deferred_id: &str) -> Result<()>;

    fn delete_git_deferred_by_run(&self, run_id: &str) -> Result<()>;
}
