//! Memory vs identity discrimination and durable identity proposals.
//!
//! Memory (`MEMORY.md`, `memory/*.md`) writes publish immediately.
//! Identity (`SOUL.md`, `agent.yaml`) edits become proposals until the owner Applies.

mod apply;
mod classify;
mod create;
mod diff;
mod memory;
mod memory_index;
mod notices;
mod save_files;
mod save_rules;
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
pub use memory_index::compact_memory_for_launch;
pub use notices::{compose_notice_prompt, queue_proposal_notice, take_undelivered_notice_prompt};
pub use save_files::{TurnEnd, save_after_turn, save_working_copy};
pub use workcopy::{WorkingCopy, save_leftover_copies, stage_working_copy};
