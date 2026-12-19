//! Hybrid Git coordination: live shared checkout by default, short-lived
//! isolated clones only when concurrent writers need the same repository.

mod integrate;
mod lease;
mod recover;
mod repo;
mod wire;

pub use integrate::{FinishOutcome, finish_owner, finish_run};
pub use lease::{AcquireOutcome, PathGrant, WriterRequest, acquire_writers};
pub use recover::{drop_deferred_run, reconcile_interrupted_git};
pub use repo::canonical_project_path;
pub use wire::{PreparedTurn, finish_run_git, prepare_turn_checkout, resume_deferred_turns};

use crate::storage::Storage;

pub fn list_checkouts(
    storage: &Storage,
    canonical_path: &str,
) -> anyhow::Result<Vec<crate::storage::GitCheckoutRecord>> {
    storage.store().list_git_checkouts(canonical_path)
}

pub fn isolated_checkout_count(storage: &Storage, canonical_path: &str) -> anyhow::Result<usize> {
    Ok(storage.store().list_git_checkouts(canonical_path)?.len())
}
