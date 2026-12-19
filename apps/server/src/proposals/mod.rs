//! Memory vs identity discrimination and durable identity proposals.
//!
//! Memory (`MEMORY.md`, `memory/*.md`) writes publish immediately.
//! Identity (`SOUL.md`, `agent.yaml`) edits become proposals until the owner Applies.

mod apply;
mod classify;
mod create;
mod diff;
mod memory;
mod workcopy;

pub use apply::{
    ApplyError, apply_error_message, apply_proposal, record_proposal_resolved, reject_proposal,
    steer_proposal,
};
pub use classify::{
    ClassifiedDestination, ClassifyError, DestinationKind, classify_agent_destination,
    reject_symlink, reject_unsafe_bytes,
};
pub use create::{
    ProposeFileInput, ProposeIdentityRequest, create_identity_proposal,
    create_identity_proposal_ex, record_proposal_created,
};
pub use diff::unified_diff;
pub use memory::{MemoryWriteOutcome, merge_unambiguous, write_memory_checked};
pub use workcopy::{ReconcileReport, WorkingCopy, reconcile_working_copy, stage_working_copy};
