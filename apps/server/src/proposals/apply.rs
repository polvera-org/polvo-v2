use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;

use crate::spaces::fs::save_file;
use crate::spaces::git::checkpoint_space;
use crate::spaces::lock::lock_agent_files;
use crate::spaces::schema::{AgentYaml, load_and_validate_space, sha256_hex};
use crate::storage::Storage;
use crate::types::{EventEnvelope, ProposalRecord, ProposalState};

use super::identity::{DestinationKind, classify_agent_destination, reject_symlink};

#[derive(Debug)]
pub enum ApplyError {
    NotFound,
    StaleBase {
        path: String,
        current_revision: String,
    },
    InvalidSchema(String),
    NotPending(ProposalState),
    Other(anyhow::Error),
}

impl From<anyhow::Error> for ApplyError {
    fn from(value: anyhow::Error) -> Self {
        Self::Other(value)
    }
}

pub fn apply_proposal(
    storage: &Storage,
    space_id: &str,
    space_root: &Path,
    proposal_id: &str,
) -> Result<(ProposalRecord, bool), ApplyError> {
    let _guard = lock_agent_files(space_root);
    let proposal = load_owned(storage, space_id, proposal_id)?;
    if proposal.state == ProposalState::Applied {
        return Ok((proposal, true));
    }
    if proposal.state != ProposalState::Pending {
        return Err(ApplyError::NotPending(proposal.state));
    }
    recheck_files(space_root, &proposal)?;
    write_files(space_id, space_root, &proposal)?;
    load_and_validate_space(space_root, space_id)
        .map_err(|e| ApplyError::InvalidSchema(e.to_string()))?;
    let paths: Vec<&str> = proposal.files.iter().map(|f| f.path.as_str()).collect();
    let _ = checkpoint_space(
        space_root,
        "user",
        &format!("Apply identity proposal {}", proposal.id),
        Some(&paths),
    );
    let updated = storage.store().update_proposal_state(
        space_id,
        proposal_id,
        ProposalState::Applied,
        None,
    )?;
    let _ = crate::proposals::queue_proposal_notice(storage, &updated, "applied");
    Ok((updated, false))
}

pub fn reject_proposal(
    storage: &Storage,
    space_id: &str,
    proposal_id: &str,
) -> Result<(ProposalRecord, bool), ApplyError> {
    let proposal = load_owned(storage, space_id, proposal_id)?;
    if proposal.state == ProposalState::Rejected {
        return Ok((proposal, true));
    }
    if proposal.state != ProposalState::Pending {
        return Err(ApplyError::NotPending(proposal.state));
    }
    let updated = storage.store().update_proposal_state(
        space_id,
        proposal_id,
        ProposalState::Rejected,
        None,
    )?;
    let _ = crate::proposals::queue_proposal_notice(storage, &updated, "rejected");
    Ok((updated, false))
}

pub fn steer_proposal(
    storage: &Storage,
    space_id: &str,
    proposal_id: &str,
    feedback: &str,
) -> Result<(ProposalRecord, bool), ApplyError> {
    let feedback = feedback.trim();
    if feedback.is_empty() {
        return Err(ApplyError::InvalidSchema(
            "steer feedback is required".to_string(),
        ));
    }
    let proposal = load_owned(storage, space_id, proposal_id)?;
    if proposal.state == ProposalState::Steered {
        return Ok((proposal, true));
    }
    if proposal.state != ProposalState::Pending {
        return Err(ApplyError::NotPending(proposal.state));
    }
    let updated = storage.store().update_proposal_state(
        space_id,
        proposal_id,
        ProposalState::Steered,
        Some(feedback),
    )?;
    let _ = crate::proposals::queue_proposal_notice(storage, &updated, "steered");
    Ok((updated, false))
}

pub fn record_proposal_resolved(
    storage: &Storage,
    proposal: &ProposalRecord,
    decision: &str,
) -> Result<Option<EventEnvelope>> {
    let Some(thread_id) = proposal.thread_id.as_deref() else {
        return Ok(None);
    };
    let data = serde_json::json!({
        "proposal_id": proposal.id,
        "agent_id": proposal.agent_id,
        "decision": decision,
        "state": proposal.state.as_str(),
        "steer_feedback": proposal.steer_feedback,
        "takes_effect": if decision == "applied" { "next_launch" } else { "none" },
    });
    Ok(Some(storage.record_simple_event(
        &proposal.space_id,
        thread_id,
        proposal.run_id.as_deref(),
        "proposal.resolved",
        &data,
    )?))
}

fn load_owned(
    storage: &Storage,
    space_id: &str,
    proposal_id: &str,
) -> Result<ProposalRecord, ApplyError> {
    storage
        .store()
        .get_proposal(space_id, proposal_id)?
        .ok_or(ApplyError::NotFound)
}

fn recheck_files(space_root: &Path, proposal: &ProposalRecord) -> Result<(), ApplyError> {
    for file in &proposal.files {
        let dest = classify_agent_destination(&proposal.agent_id, &file.path)
            .map_err(|e| ApplyError::InvalidSchema(e.message))?;
        if dest.kind != DestinationKind::Identity {
            return Err(ApplyError::InvalidSchema(
                "proposal contains a non-identity path".to_string(),
            ));
        }
        let abs = space_root.join(&file.path);
        reject_symlink(&abs).map_err(|e| ApplyError::InvalidSchema(e.message))?;
        let current = std::fs::read(&abs).unwrap_or_default();
        let current_rev = if abs.is_file() {
            sha256_hex(&current)
        } else {
            String::new()
        };
        if current_rev != file.base_revision {
            return Err(ApplyError::StaleBase {
                path: file.path.clone(),
                current_revision: current_rev,
            });
        }
        if dest.agent_rel == "agent.yaml" {
            let parsed: AgentYaml = serde_yaml::from_str(&file.proposed_text)
                .map_err(|e| ApplyError::InvalidSchema(format!("invalid YAML: {e}")))?;
            if parsed.id != proposal.agent_id {
                return Err(ApplyError::InvalidSchema(
                    "agent.yaml id must not change".to_string(),
                ));
            }
        }
    }
    Ok(())
}

fn write_files(
    space_id: &str,
    space_root: &Path,
    proposal: &ProposalRecord,
) -> Result<(), ApplyError> {
    let empty = HashMap::new();
    for file in &proposal.files {
        let rel = file.path.strip_prefix("agents/").unwrap_or(&file.path);
        save_file(
            space_id,
            space_root,
            &empty,
            "agents",
            rel,
            &file.proposed_text,
            Some(&file.base_revision),
        )
        .map_err(|e| ApplyError::Other(anyhow::anyhow!(e.to_string())))?;
    }
    Ok(())
}

pub fn apply_error_message(err: &ApplyError) -> String {
    match err {
        ApplyError::NotFound => "proposal not found".to_string(),
        ApplyError::StaleBase { path, .. } => {
            format!("stale base for {path}; compare or regenerate, owner edits were preserved")
        }
        ApplyError::InvalidSchema(m) => m.clone(),
        ApplyError::NotPending(s) => format!("proposal is {}", s.as_str()),
        ApplyError::Other(e) => e.to_string(),
    }
}
