use std::path::Path;

use anyhow::{Result, bail};
use sha2::{Digest, Sha256};

use crate::spaces::schema::{AgentYaml, sha256_hex};
use crate::storage::Storage;
use crate::types::{NewProposal, NewProposalFile, ProposalRecord, ProposalState};

use super::classify::{
    DestinationKind, classify_agent_destination, reject_symlink, reject_unsafe_bytes,
};
use super::diff::unified_diff;

pub struct ProposeFileInput {
    pub path: String,
    pub content: String,
}

pub struct ProposeIdentityRequest<'a> {
    pub storage: &'a Storage,
    pub space_id: &'a str,
    pub space_root: &'a Path,
    pub agent_id: &'a str,
    pub thread_id: Option<&'a str>,
    pub run_id: Option<&'a str>,
    pub reason: &'a str,
    pub files: &'a [ProposeFileInput],
}

#[allow(clippy::too_many_arguments)]
pub fn create_identity_proposal(
    storage: &Storage,
    space_id: &str,
    space_root: &Path,
    agent_id: &str,
    thread_id: Option<&str>,
    run_id: Option<&str>,
    reason: &str,
    files: &[ProposeFileInput],
) -> Result<ProposalRecord> {
    create_identity_proposal_ex(&ProposeIdentityRequest {
        storage,
        space_id,
        space_root,
        agent_id,
        thread_id,
        run_id,
        reason,
        files,
    })
    .map(|(p, _)| p)
}

pub fn create_identity_proposal_ex(
    req: &ProposeIdentityRequest<'_>,
) -> Result<(ProposalRecord, bool)> {
    let storage = req.storage;
    let space_id = req.space_id;
    let space_root = req.space_root;
    let agent_id = req.agent_id;
    let thread_id = req.thread_id;
    let run_id = req.run_id;
    let reason = req.reason;
    let files = req.files;
    if files.is_empty() {
        bail!("at least one identity file is required");
    }
    let mut new_files = Vec::new();
    let mut requested_access = Vec::new();
    for file in files {
        let prepared = prepare_identity_file(space_root, agent_id, file)?;
        requested_access.extend(prepared.1);
        new_files.push(prepared.0);
    }
    // This proposal replaces every pending one that shares a file with it, so it takes over the
    // files that only those have.
    let pending = storage
        .store()
        .list_proposals(space_id, Some(ProposalState::Pending), None)?;
    let is_new = |path: &str| new_files.iter().any(|f: &NewProposalFile| f.path == path);
    let mut taken_over = Vec::new();
    for old in pending.into_iter().filter(|p| p.agent_id == agent_id) {
        if !old.files.iter().any(|f| is_new(&f.path)) {
            continue;
        }
        for file in old.files.into_iter().filter(|f| !is_new(&f.path)) {
            if file.path.ends_with("/agent.yaml") {
                requested_access.extend(old.requested_access.iter().cloned());
            }
            taken_over.push(NewProposalFile {
                path: file.path,
                base_revision: file.base_revision,
                proposed_bytes: file.proposed_text.into_bytes(),
                diff_text: file.diff_text,
            });
        }
    }
    new_files.extend(taken_over);
    requested_access.sort();
    requested_access.dedup();

    let content_hash = hash_proposal(agent_id, &new_files);
    if let Some(existing) =
        storage
            .store()
            .find_pending_by_hash(space_id, agent_id, &content_hash)?
    {
        return Ok((existing, false));
    }

    let paths: Vec<String> = new_files.iter().map(|f| f.path.clone()).collect();
    let _ = storage
        .store()
        .supersede_pending_for_paths(space_id, agent_id, &paths, None)?;

    let group_id = format!("grp_{}", &content_hash[..12]);
    let rec = storage.store().insert_proposal(&NewProposal {
        space_id: space_id.to_string(),
        agent_id: agent_id.to_string(),
        thread_id: thread_id.map(str::to_string),
        run_id: run_id.map(str::to_string),
        group_id,
        reason: reason.trim().to_string(),
        requested_access,
        content_hash,
        files: new_files,
    })?;
    Ok((rec, true))
}

fn prepare_identity_file(
    space_root: &Path,
    agent_id: &str,
    file: &ProposeFileInput,
) -> Result<(NewProposalFile, Vec<String>)> {
    let dest =
        classify_agent_destination(agent_id, &file.path).map_err(|e| anyhow::anyhow!(e.message))?;
    if dest.kind != DestinationKind::Identity {
        bail!(
            "'{}' is a direct memory path, not an identity proposal",
            dest.agent_rel
        );
    }
    reject_unsafe_bytes(file.content.as_bytes()).map_err(|e| anyhow::anyhow!(e.message))?;
    let abs = space_root.join(&dest.space_rel);
    reject_symlink(&abs).map_err(|e| anyhow::anyhow!(e.message))?;

    let mut requested = Vec::new();
    if dest.agent_rel == "agent.yaml" {
        requested = validate_proposed_yaml(space_root, agent_id, &file.content)?;
    }

    let current_bytes = std::fs::read(&abs).unwrap_or_default();
    let base_revision = if abs.is_file() {
        sha256_hex(&current_bytes)
    } else {
        String::new()
    };
    let current_text = String::from_utf8_lossy(&current_bytes);
    Ok((
        NewProposalFile {
            path: dest.space_rel.clone(),
            base_revision,
            proposed_bytes: file.content.as_bytes().to_vec(),
            diff_text: unified_diff(&dest.space_rel, &current_text, &file.content),
        },
        requested,
    ))
}

fn validate_proposed_yaml(space_root: &Path, agent_id: &str, content: &str) -> Result<Vec<String>> {
    let proposed: AgentYaml = serde_yaml::from_str(content)
        .map_err(|e| anyhow::anyhow!("invalid YAML in agent.yaml: {e}"))?;
    if proposed.id != agent_id {
        bail!("agent.yaml id must remain '{agent_id}'");
    }
    let current_path = space_root.join("agents").join(agent_id).join("agent.yaml");
    let current: AgentYaml = if current_path.is_file() {
        serde_yaml::from_slice(&std::fs::read(&current_path)?)?
    } else {
        proposed.clone()
    };
    let mut added = Vec::new();
    for alias in &proposed.credential_aliases {
        if !current.credential_aliases.iter().any(|a| a == alias) {
            added.push(format!("credential:{alias}"));
        }
    }
    for skill in &proposed.skills {
        if !current.skills.iter().any(|s| s == skill) {
            added.push(format!("skill:{skill}"));
        }
    }
    for project in &proposed.projects {
        if !current.projects.iter().any(|p| p == project) {
            added.push(format!("project:{project}"));
        }
    }
    Ok(added)
}

fn hash_proposal(agent_id: &str, files: &[NewProposalFile]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(agent_id.as_bytes());
    let mut ordered = files.to_vec();
    ordered.sort_by(|a, b| a.path.cmp(&b.path));
    for file in ordered {
        hasher.update(file.path.as_bytes());
        hasher.update(file.base_revision.as_bytes());
        hasher.update(&file.proposed_bytes);
    }
    hex::encode(hasher.finalize())
}

pub fn record_proposal_created(
    storage: &Storage,
    proposal: &ProposalRecord,
) -> Result<Option<crate::types::EventEnvelope>> {
    let Some(thread_id) = proposal.thread_id.as_deref() else {
        return Ok(None);
    };
    let data = serde_json::json!({
        "proposal_id": proposal.id,
        "agent_id": proposal.agent_id,
        "group_id": proposal.group_id,
        "reason": proposal.reason,
        "paths": proposal.files.iter().map(|f| f.path.clone()).collect::<Vec<_>>(),
        "requested_access": proposal.requested_access,
        "state": proposal.state.as_str(),
    });
    Ok(Some(storage.record_simple_event(
        &proposal.space_id,
        thread_id,
        proposal.run_id.as_deref(),
        "proposal.created",
        &data,
    )?))
}
