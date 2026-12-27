use anyhow::{Result, anyhow};

use crate::storage::Storage;
use crate::types::{AgentId, ProposalNotice, ProposalRecord, ProposalState, SpaceId};

use super::identity::identity_file;
use super::workcopy::{WorkingCopy, files_in};

const MAX_LISTED_DRAFTS: usize = 20;

pub fn queue_proposal_notice(
    storage: &Storage,
    proposal: &ProposalRecord,
    decision: &str,
) -> Result<()> {
    storage.insert_proposal_notice(
        &proposal.space_id,
        &proposal.agent_id,
        proposal.thread_id.as_ref(),
        &proposal.id,
        decision,
        proposal.steer_feedback.as_deref(),
    )
}

/// The decisions that no successful turn of the agent has carried yet, as text, and the ids to mark
/// with `mark_proposal_notices_delivered` once a turn with that text has succeeded.
pub fn undelivered_notice_prompt(
    storage: &Storage,
    space_id: &SpaceId,
    agent_id: &AgentId,
) -> Result<Option<(String, Vec<String>)>> {
    let notices = storage.list_undelivered_proposal_notices(space_id, agent_id)?;
    if notices.is_empty() {
        return Ok(None);
    }
    let ids = notices.iter().map(|n| n.id.clone()).collect();
    Ok(Some((compose_notice_prompt(&notices), ids)))
}

pub fn compose_notice_prompt(notices: &[ProposalNotice]) -> String {
    let mut out = String::from("Owner decisions on your identity proposals:\n");
    for notice in notices {
        out.push_str(&format_notice(notice));
        out.push('\n');
    }
    out.push_str(
        "Approved identity changes take effect on the next launch. \
A steer is feedback for a replacement proposal, not an approval.",
    );
    out
}

/// What the previous run of this chat could not save, and the drafts in the agent's folder.
pub fn unsaved_files_prompt(storage: &Storage, copy: &WorkingCopy) -> Result<Option<String>> {
    let chat = storage
        .get_thread_snapshot(&copy.space_id, &copy.thread_id)
        .map_err(|err| anyhow!("{err:?}"))?;
    let previous = chat.runs.iter().take_while(|run| run.id != copy.run_id);
    let last_run = previous.last().map(|run| &run.id);
    let mut out = String::new();
    for item in chat
        .file_syncs
        .iter()
        .filter(|sync| Some(&sync.run_id) == last_run)
        .flat_map(|sync| &sync.items)
        .filter(|item| item.action == "not_saved")
    {
        let reason = item.reason.as_deref().unwrap_or_default();
        out.push_str(&format!("- {}: {reason}\n", item.path));
    }
    if !out.is_empty() {
        out.insert_str(0, "Not saved after your last turn in this chat:\n");
    }

    let drafts = files_in(&copy.self_dir().join("drafts"))?.files;
    if !drafts.is_empty() {
        out.push_str("Your drafts:\n");
        for path in drafts.keys().take(MAX_LISTED_DRAFTS) {
            out.push_str(&format!("- drafts/{path}\n"));
        }
        if drafts.len() > MAX_LISTED_DRAFTS {
            let more = drafts.len() - MAX_LISTED_DRAFTS;
            out.push_str(&format!("... and {more} more in drafts/\n"));
        }
    }

    Ok((!out.is_empty()).then_some(out))
}

/// Puts the identity files that wait for the owner in the copy's `waiting_dir`, and gives their
/// names. A new edit of such a file replaces the one that waits, so the agent must be able to read it.
pub fn stage_waiting_files(storage: &Storage, copy: &WorkingCopy) -> Result<Vec<String>> {
    let mut names = Vec::new();
    let pending = storage.list_proposals(&copy.space_id, Some(ProposalState::Pending), None)?;
    for file in pending
        .iter()
        .filter(|proposal| proposal.agent_id == copy.agent_id)
        .flat_map(|proposal| &proposal.files)
    {
        let name = identity_file(&copy.agent_id, &file.path)?;
        std::fs::create_dir_all(copy.waiting_dir())?;
        std::fs::write(copy.waiting_dir().join(name), &file.proposed_text)?;
        names.push(name.to_string());
    }
    Ok(names)
}

fn format_notice(notice: &ProposalNotice) -> String {
    match notice.decision.as_str() {
        "applied" => format!(
            "- Proposal {} was applied. The identity change takes effect on the next launch.",
            notice.proposal_id
        ),
        "rejected" => format!(
            "- Proposal {} was rejected. Current identity files were left unchanged.",
            notice.proposal_id
        ),
        "steered" => format!(
            "- Proposal {} was steered: {}",
            notice.proposal_id,
            notice
                .feedback
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("please revise the proposal")
        ),
        other => format!("- Proposal {} was {other}.", notice.proposal_id),
    }
}
