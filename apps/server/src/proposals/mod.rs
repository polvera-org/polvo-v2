//! What happens to the files an agent changed about itself.
//!
//! Memory and skills are saved after the turn.
//! Identity (`SOUL.md`, `agent.yaml`) edits become proposals until the owner applies them.

mod apply;
mod create;
mod diff;
mod identity;
mod memory;
mod memory_index;
mod notices;
mod save_files;
mod save_rules;
mod workcopy;

pub use apply::{
    ApplyError, apply_proposal, record_proposal_resolved, reject_proposal, steer_proposal,
};
pub use create::{
    ProposeFileInput, ProposeIdentityRequest, create_identity_proposal, record_proposal_created,
};
pub use diff::unified_diff;
pub use identity::identity_file;
pub use memory::merge_unambiguous;
pub use memory_index::{MEMORY_MD_BYTES, compact_memory_for_launch};
pub use notices::{
    compose_notice_prompt, queue_proposal_notice, stage_waiting_files,
    take_undelivered_notice_prompt, unsaved_files_prompt,
};
pub use save_files::{TurnEnd, save_after_turn, save_working_copy};
pub use workcopy::{WorkingCopy, save_leftover_copies, stage_working_copy};
