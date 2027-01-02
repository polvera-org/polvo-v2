use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::spaces::agent_ids::{SaveAgentError, free_name_in_space, save_agent};
use crate::spaces::create_agent::record_main_delegation;
use crate::spaces::git::checkpoint_space;
use crate::spaces::lock::lock_agent_files;
pub use crate::spaces::save_failures::{ProfileError, SpaceFailures};
use crate::spaces::schema::{
    AgentYaml, atomic_write, load_and_validate_space, remove_agent_folder, remove_agent_yaml,
    sha256_hex, stage_and_publish_agent,
};
use crate::storage::{AgentBusy, AgentInUse, Storage};
use crate::types::{AgentDetail, AgentMembership, AgentMembershipGroup, CreateAgentRequest};
use crate::types::{AgentId, AgentLink, SpaceId, SpaceRecord};

pub fn identity_revision(agent: &AgentDetail) -> String {
    let payload = format!(
        "{}\n{}\n{}\n{}\n{}\n{}",
        agent.name,
        agent.role,
        agent.color,
        agent.shape.as_deref().unwrap_or(""),
        agent.avatar.as_deref().unwrap_or(""),
        agent.soul
    );
    sha256_hex(payload.as_bytes())
}

pub fn attach_profile_ids(storage: &Storage, space_id: &SpaceId, agents: &mut [AgentDetail]) {
    let Ok(links) = storage.list_space_agent_links(space_id) else {
        return;
    };
    for agent in agents {
        agent.profile_id = links
            .iter()
            .find(|link| link.agent_id == agent.id)
            .map(|link| link.profile_id.clone());
    }
}

pub fn memberships_for_space(
    storage: &Storage,
    space_id: &SpaceId,
    agents: &[AgentDetail],
) -> Result<Vec<AgentMembershipGroup>> {
    agents
        .iter()
        .map(|agent| {
            Ok(AgentMembershipGroup {
                agent_id: agent.id.clone(),
                spaces: memberships_for_agent(storage, space_id, &agent.id)?,
            })
        })
        .collect()
}

/// A failed read is an error and never "in no other space": a save would then take the agent out of
/// the spaces that are missing here.
fn memberships_for_agent(
    storage: &Storage,
    space_id: &SpaceId,
    agent_id: &AgentId,
) -> Result<Vec<AgentMembership>> {
    let links = match storage.get_agent_profile_id(space_id, agent_id)? {
        Some(profile_id) => storage.list_profile_links(&profile_id)?,
        None => Vec::new(),
    };
    Ok(storage
        .list_spaces()?
        .into_iter()
        .filter_map(|space| {
            membership_row(storage, space_id, agent_id, &space.id, &space.name, &links)
        })
        .collect())
}

fn membership_row(
    storage: &Storage,
    current_space: &SpaceId,
    current_agent: &AgentId,
    space_id: &SpaceId,
    name: &str,
    links: &[AgentLink],
) -> Option<AgentMembership> {
    // The links say if the agent is there. So a space whose row cannot be read is still listed,
    // and it does not stop the others.
    let rec = match storage.get_space(space_id) {
        Ok(Some(rec)) if !rec.root_path.is_empty() => Some(rec),
        Ok(_) => return None,
        Err(_) => None,
    };
    let linked = links.iter().find(|link| link.space_id == *space_id);
    let assigned = if space_id == current_space {
        true
    } else {
        linked.is_some()
    };
    let local_id = if space_id == current_space {
        Some(current_agent.clone())
    } else {
        linked.map(|link| link.agent_id.clone())
    };
    let main = rec.is_some_and(|rec| local_id.as_ref() == Some(&rec.main_agent_id));
    Some(AgentMembership {
        space_id: space_id.clone(),
        name: name.to_string(),
        assigned,
        main,
        agent_id: local_id,
    })
}

pub fn apply_space_access(
    storage: &Storage,
    space_id: &SpaceId,
    agent_id: &AgentId,
    space_ids: &[SpaceId],
    failed: &mut SpaceFailures,
) -> Result<(), ProfileError> {
    if space_ids.is_empty() {
        return Err(ProfileError::Invalid(
            "an agent must remain in at least one space".into(),
        ));
    }
    let source = load_agent(storage, space_id, agent_id)?;
    let profile_id = ensure_profile(storage, space_id, agent_id, &source)?;
    let wanted = unique_ids(space_ids);
    share_into_spaces(storage, space_id, &source, &profile_id, &wanted, failed)?;
    revoke_missing_spaces(storage, &profile_id, &wanted, failed)
}

pub fn propagate_identity(
    storage: &Storage,
    space_id: &SpaceId,
    agent_id: &AgentId,
    failed: &mut SpaceFailures,
) -> Result<(), ProfileError> {
    let Some(profile_id) = storage
        .get_agent_profile_id(space_id, agent_id)
        .map_err(|e| ProfileError::Invalid(e.to_string()))?
    else {
        return Ok(());
    };
    let source = load_agent(storage, space_id, agent_id)?;
    let next_rev = identity_revision(&source);
    let links = storage
        .list_profile_links(&profile_id)
        .map_err(|e| ProfileError::Invalid(e.to_string()))?;
    // A space that cannot take the change now does not hold back the others.
    for link in links {
        if link.space_id == *space_id && link.agent_id == *agent_id {
            let _ = storage.update_link_revision(&link.space_id, &link.agent_id, &next_rev);
            continue;
        }
        if let Err(why) = propagate_one(storage, &link, &source, &next_rev) {
            let what = |name: &str| format!("{name} is not updated");
            failed.add(storage, &link.space_id, what, why);
        }
    }
    Ok(())
}

pub fn unlink_deleted_agent(storage: &Storage, space_id: &SpaceId, agent_id: &AgentId) {
    let _ = storage.unlink_space_agent(space_id, agent_id);
}

fn ensure_profile(
    storage: &Storage,
    space_id: &SpaceId,
    agent_id: &AgentId,
    agent: &AgentDetail,
) -> Result<String, ProfileError> {
    if let Some(existing) = storage
        .get_agent_profile_id(space_id, agent_id)
        .map_err(|e| ProfileError::Invalid(e.to_string()))?
    {
        return Ok(existing);
    }
    let profile_id = storage
        .create_agent_profile(&agent.name)
        .map_err(|e| ProfileError::Invalid(e.to_string()))?;
    storage
        .link_space_agent(space_id, agent_id, &profile_id, &identity_revision(agent))
        .map_err(|e| ProfileError::Invalid(e.to_string()))?;
    Ok(profile_id)
}

fn share_into_spaces(
    storage: &Storage,
    source_space: &SpaceId,
    source: &AgentDetail,
    profile_id: &str,
    wanted: &[SpaceId],
    failed: &mut SpaceFailures,
) -> Result<(), ProfileError> {
    let links = storage
        .list_profile_links(profile_id)
        .map_err(|e| ProfileError::Invalid(e.to_string()))?;
    for dest_id in wanted {
        if dest_id == source_space {
            continue;
        }
        if links.iter().any(|link| link.space_id == *dest_id) {
            continue;
        }
        if let Err(why) = share_into_one(storage, dest_id, source, profile_id) {
            let what = |name: &str| format!("{name} did not get the agent");
            failed.add(storage, dest_id, what, why);
        }
    }
    Ok(())
}

fn share_into_one(
    storage: &Storage,
    dest_id: &SpaceId,
    source: &AgentDetail,
    profile_id: &str,
) -> Result<(), ProfileError> {
    let rec = space_to_write(storage, dest_id)?;
    if rec.root_path.is_empty() {
        return Err(ProfileError::Invalid(format!(
            "space '{dest_id}' is not a Git space"
        )));
    }
    let root = PathBuf::from(&rec.root_path);
    let _guard = lock_agent_files(&root);
    let (id, name) = free_name_in_space(storage, &root, dest_id, &source.name, None)
        .map_err(|e| ProfileError::Invalid(e.to_string()))?;
    let created = stage_and_publish_agent(
        &root,
        dest_id,
        &CreateAgentRequest {
            id: Some(id),
            name,
            role: Some(source.role.clone()),
            color: Some(source.color.clone()),
            shape: source.shape.clone(),
            soul: Some(source.soul.clone()),
            skills: Some(Vec::new()),
            projects: Some(Vec::new()),
            ..CreateAgentRequest::default()
        },
    )
    .map_err(|e| ProfileError::Invalid(e.to_string()))?;
    let linked = write_avatar(&root, &created.id, source.avatar.as_deref())
        .and_then(|()| load_agent(storage, dest_id, &created.id))
        .and_then(|dest| {
            storage
                .link_space_agent(dest_id, &created.id, profile_id, &identity_revision(&dest))
                .map_err(|e| ProfileError::Invalid(e.to_string()))
        });
    // A copy that is not linked goes again: the space did not get the agent, and the next save
    // makes no second one.
    if let Err(why) = linked {
        remove_agent_folder(&root, &created.id);
        return Err(why);
    }
    let _ = storage.sync_space_agents(dest_id, &[(created.id.clone(), created.name.clone())]);
    let _ = record_main_delegation(&root, &rec.main_agent_id, &created.id);
    let agent_rel = format!("agents/{}", created.id);
    let main_yaml = format!("agents/{}/agent.yaml", rec.main_agent_id);
    let _ = checkpoint_space(
        &root,
        "user",
        &format!("Share agent {}", source.name),
        Some(&[agent_rel.as_str(), main_yaml.as_str()]),
    );
    Ok(())
}

fn revoke_missing_spaces(
    storage: &Storage,
    profile_id: &str,
    wanted: &[SpaceId],
    failed: &mut SpaceFailures,
) -> Result<(), ProfileError> {
    let links = storage
        .list_profile_links(profile_id)
        .map_err(|e| ProfileError::Invalid(e.to_string()))?;
    // Nothing is taken away while a space did not get it: the agent could end up in none.
    let every_space_has_it = failed.is_empty();
    for link in links {
        if wanted.contains(&link.space_id) {
            continue;
        }
        let removed = if every_space_has_it {
            revoke_one(storage, &link)
        } else {
            let why = "nothing is taken away until every space has it";
            Err(ProfileError::Invalid(why.into()))
        };
        if let Err(why) = removed {
            let what = |name: &str| format!("The agent stays in {name}");
            failed.add(storage, &link.space_id, what, why);
        }
    }
    Ok(())
}

fn revoke_one(storage: &Storage, link: &AgentLink) -> Result<(), ProfileError> {
    let rec = space_to_write(storage, &link.space_id)?;
    if rec.main_agent_id == link.agent_id {
        return Err(ProfileError::MainProtected(
            "it is the main agent there".into(),
        ));
    }
    let root = PathBuf::from(&rec.root_path);
    let _guard = lock_agent_files(&root);
    let changed = storage
        .unless_in_use(&link.space_id, &link.agent_id, || {
            remove_agent_yaml(&root, &link.agent_id)
        })
        .map_err(|e| ProfileError::Invalid(e.to_string()))?
        .map_err(|why| {
            ProfileError::Busy(
                match why {
                    AgentInUse::Workflow(_) => {
                        "a workflow that is still running needs it there. Stop it, or wait for it."
                    }
                    AgentInUse::Turn(_) => "it is working there.",
                }
                .into(),
            )
        })?
        .map_err(|e| ProfileError::Invalid(e.to_string()))?;
    remove_agent_folder(&root, &link.agent_id);
    storage
        .unlink_space_agent(&link.space_id, &link.agent_id)
        .map_err(|e| ProfileError::Invalid(e.to_string()))?;
    let _ = checkpoint_space(
        &root,
        "user",
        &format!("Remove shared agent {}", link.agent_id),
        Some(&changed.iter().map(String::as_str).collect::<Vec<_>>()),
    );
    Ok(())
}

fn propagate_one(
    storage: &Storage,
    link: &AgentLink,
    source: &AgentDetail,
    next_rev: &str,
) -> Result<(), ProfileError> {
    let rec = space_to_write(storage, &link.space_id)?;
    let root = PathBuf::from(&rec.root_path);
    let _guard = lock_agent_files(&root);
    let dest = load_agent(storage, &link.space_id, &link.agent_id)?;
    let current = identity_revision(&dest);
    if current == next_rev {
        let _ = storage.update_link_revision(&link.space_id, &link.agent_id, next_rev);
        return Ok(());
    }
    if !link.last_synced_revision.is_empty() && current != link.last_synced_revision {
        return Err(ProfileError::Diverged(
            "the copy there was changed on its own. Resolve that copy before you share this edit."
                .into(),
        ));
    }
    let agent_id = write_identity(storage, &root, &rec, &link.agent_id, source)?;
    // Its own revision: its name can have a number that the source has not.
    let saved = load_agent(storage, &link.space_id, &agent_id)?;
    let _ = storage.update_link_revision(&link.space_id, &agent_id, &identity_revision(&saved));
    Ok(())
}

/// Another space that a shared agent changes. A space from an older version can be in a project,
/// and agents of that project could then change its Git config, which Polvo runs when it commits.
fn space_to_write(storage: &Storage, space_id: &SpaceId) -> Result<SpaceRecord, ProfileError> {
    let invalid = |e: anyhow::Error| ProfileError::Invalid(e.to_string());
    let rec = storage
        .get_space(space_id)
        .map_err(invalid)?
        .ok_or_else(|| ProfileError::Invalid(format!("space '{space_id}' was not found")))?;
    let root = PathBuf::from(&rec.root_path);
    let root = root.canonicalize().unwrap_or(root);
    if let Some(project) = storage
        .projects_overlapping(&root)
        .map_err(invalid)?
        .first()
    {
        return Err(ProfileError::Invalid(format!(
            "The space {} is inside the project {}, or holds it, so agents of that project could change it. Move the space out of the project, or detach the project.",
            rec.name,
            project.display()
        )));
    }
    Ok(rec)
}

fn write_identity(
    storage: &Storage,
    root: &Path,
    space: &SpaceRecord,
    agent_id: &AgentId,
    source: &AgentDetail,
) -> Result<AgentId, ProfileError> {
    let yaml_path = root
        .join("agents")
        .join(agent_id.as_str())
        .join("agent.yaml");
    let bytes = std::fs::read(&yaml_path).map_err(|e| ProfileError::Invalid(e.to_string()))?;
    let before: AgentYaml =
        serde_yaml::from_slice(&bytes).map_err(|e| ProfileError::Invalid(e.to_string()))?;
    let mut yaml = before.clone();
    if without_number(&source.name) != without_number(&before.name) {
        yaml.name = source.name.clone();
    }
    yaml.role = source.role.clone();
    yaml.color = source.color.clone();
    yaml.shape = source.shape.clone();
    yaml.avatar = source.avatar.clone();
    let soul = Some(source.soul.as_str());
    save_agent(storage, root, &space.id, agent_id, &before, yaml, soul).map_err(|e| match e {
        SaveAgentError::Busy(busy) => {
            let why = match busy {
                AgentBusy::Working => "it is working there",
                AgentBusy::ProposalPending => "it has a change there that waits for your answer",
            };
            ProfileError::Busy(why.into())
        }
        SaveAgentError::Invalid(msg) => ProfileError::Invalid(msg),
        SaveAgentError::Failed(e) => ProfileError::Invalid(format!("{e:#}")),
    })
}

/// "Nexo" for "Nexo 2". A space gives the number when the name is taken there, so it says nothing
/// about the other spaces.
fn without_number(name: &str) -> &str {
    match name.rsplit_once(' ') {
        Some((base, number)) if number.parse::<u32>().is_ok_and(|number| number > 1) => base,
        _ => name,
    }
}

fn write_avatar(root: &Path, agent_id: &AgentId, avatar: Option<&str>) -> Result<(), ProfileError> {
    let Some(avatar) = avatar.filter(|value| !value.is_empty()) else {
        return Ok(());
    };
    let yaml_path = root
        .join("agents")
        .join(agent_id.as_str())
        .join("agent.yaml");
    let bytes = std::fs::read(&yaml_path).map_err(|e| ProfileError::Invalid(e.to_string()))?;
    let mut yaml: AgentYaml =
        serde_yaml::from_slice(&bytes).map_err(|e| ProfileError::Invalid(e.to_string()))?;
    yaml.avatar = Some(avatar.to_string());
    let out = serde_yaml::to_string(&yaml).map_err(|e| ProfileError::Invalid(e.to_string()))?;
    atomic_write(&yaml_path, out.as_bytes()).map_err(|e| ProfileError::Invalid(e.to_string()))?;
    Ok(())
}

fn load_agent(
    storage: &Storage,
    space_id: &SpaceId,
    agent_id: &AgentId,
) -> Result<AgentDetail, ProfileError> {
    let rec = storage
        .get_space(space_id)
        .map_err(|e| ProfileError::Invalid(e.to_string()))?
        .ok_or_else(|| ProfileError::Invalid("space was not found".into()))?;
    let loaded = load_and_validate_space(Path::new(&rec.root_path), space_id)
        .map_err(|e| ProfileError::Invalid(e.to_string()))?;
    loaded
        .agents
        .into_iter()
        .find(|agent| agent.id == *agent_id)
        .ok_or_else(|| ProfileError::Invalid(format!("agent '{agent_id}' was not found")))
}

fn unique_ids(ids: &[SpaceId]) -> Vec<SpaceId> {
    let mut out = Vec::new();
    for id in ids {
        let id = SpaceId::from(id.as_str().trim());
        if id.as_str().is_empty() || out.contains(&id) {
            continue;
        }
        out.push(id);
    }
    out
}
