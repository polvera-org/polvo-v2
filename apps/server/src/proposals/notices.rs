use anyhow::Result;

use crate::storage::Storage;
use crate::types::{ProposalNotice, ProposalRecord};

pub fn queue_proposal_notice(
    storage: &Storage,
    proposal: &ProposalRecord,
    decision: &str,
) -> Result<()> {
    storage.store().insert_proposal_notice(
        &proposal.space_id,
        &proposal.agent_id,
        proposal.thread_id.as_deref(),
        &proposal.id,
        decision,
        proposal.steer_feedback.as_deref(),
    )
}

pub fn take_undelivered_notice_prompt(
    storage: &Storage,
    space_id: &str,
    agent_id: &str,
) -> Result<Option<String>> {
    let notices = storage
        .store()
        .list_undelivered_proposal_notices(space_id, agent_id)?;
    if notices.is_empty() {
        return Ok(None);
    }
    let ids: Vec<String> = notices.iter().map(|n| n.id.clone()).collect();
    let prompt = compose_notice_prompt(&notices);
    storage.store().mark_proposal_notices_delivered(&ids)?;
    Ok(Some(prompt))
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
