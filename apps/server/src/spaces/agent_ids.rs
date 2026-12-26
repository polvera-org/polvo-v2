//! The id of an agent is the name of its folder, and the folder is named after the agent.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result, bail};
use tracing::warn;

use crate::spaces::agent_references::{
    hashes, read_space_yaml, rename_in_files, renamed_workflows,
};
use crate::spaces::git::checkpoint_space;
use crate::spaces::lock::lock_agent_files;
use crate::spaces::schema::{
    AgentYaml, LoadedSpace, NAME_OF_THE_OWNER, atomic_write, load_and_validate_space, replace_id,
    slug_of, slugify_id,
};
use crate::storage::{AgentBusy, Storage};
use crate::types::{AgentId, SpaceId};

/// Why the settings of an agent were not saved.
#[derive(Debug)]
pub enum SaveAgentError {
    /// It cannot take another name now. Nothing was saved.
    Busy(AgentBusy),
    /// The owner has to change something. Nothing was saved.
    Invalid(String),
    Failed(anyhow::Error),
}

impl From<anyhow::Error> for SaveAgentError {
    fn from(err: anyhow::Error) -> Self {
        Self::Failed(err)
    }
}

/// The id and the name of an agent that wants to be called `name`. If the id is taken both get a
/// number, as in "Nexo 2". The agent's `own` id is not taken, and a name that gives no id keeps it.
pub fn free_agent_name(
    name: &str,
    own: Option<&AgentId>,
    is_taken: impl Fn(&AgentId) -> Result<bool>,
) -> Result<(AgentId, String)> {
    let Some(slug) = slug_of(name) else {
        let id = own.cloned().unwrap_or_else(|| slugify_id(name).into());
        return Ok((id, name.to_string()));
    };
    let mut id = AgentId::from(slug.as_str());
    let mut free_name = name.to_string();
    let mut number = 1;
    loop {
        // Some disks do not tell `Brain` from `brain`.
        if let Some(own) = own
            && own.as_str().eq_ignore_ascii_case(id.as_str())
        {
            return Ok((own.clone(), free_name));
        }
        if id.as_str() == "owner" {
            bail!(NAME_OF_THE_OWNER);
        }
        if !is_taken(&id)? {
            return Ok((id, free_name));
        }
        number += 1;
        id = format!("{slug}-{number}").into();
        free_name = format!("{name} {number}");
    }
}

/// [`free_agent_name`] in a space, where a deleted agent keeps its id: its chats still have it. The
/// caller holds `lock_agent_files`.
pub fn free_name_in_space(
    storage: &Storage,
    root: &Path,
    space_id: &SpaceId,
    name: &str,
    own: Option<&AgentId>,
) -> Result<(AgentId, String)> {
    free_agent_name(name, own, |id| {
        let folder = root.join("agents").join(id.as_str());
        Ok(folder.symlink_metadata().is_ok() || storage.has_agent_row(space_id, id)?)
    })
}

/// Reads the space and gives each of its agents a row, which a chat needs. It waits for a rename
/// to end, so it brings no old id back.
pub fn load_with_agent_rows(
    storage: &Storage,
    root: &Path,
    space_id: &SpaceId,
) -> Result<LoadedSpace> {
    let _files = lock_agent_files(root);
    let space = load_and_validate_space(root, space_id)?;
    let agents: Vec<(AgentId, String)> = space
        .agents
        .iter()
        .map(|agent| (agent.id.clone(), agent.name.clone()))
        .collect();
    // The files can be read all the same.
    if let Err(err) = storage.sync_space_agents(space_id, &agents) {
        warn!(%space_id, "the agents of the space got no rows: {err:#}");
    }
    Ok(space)
}

/// Saves the settings of the agent in the folder `agent_id`, which had the settings `before`. If
/// its name gives another id, its folder and all that names it follow. Returns its id.
///
/// Only a new name gets a number. One that was not changed stays, with its folder, if its id is
/// taken.
///
/// An agent that is working keeps its folder. Then a new name is refused, and other settings are
/// saved: the folder follows at a later save. The caller holds `lock_agent_files`.
pub fn save_agent(
    storage: &Storage,
    root: &Path,
    space_id: &SpaceId,
    agent_id: &AgentId,
    before: &AgentYaml,
    mut after: AgentYaml,
    soul: Option<&str>,
) -> Result<AgentId, SaveAgentError> {
    let agents = root.join("agents");
    let mut id = agent_id.clone();
    let mut changed = Vec::new();

    // `agent.yaml` is the last file of a rename. If it has an id whose folder is gone, a crash cut
    // the rename short. With that folder there, this one is a copy of it.
    let old = &before.id.without_space(space_id);
    if slug_of(old.as_str()).is_some()
        && old.as_str() != "owner"
        && *old != agent_id.without_space(space_id)
        && agents.join(old.as_str()).symlink_metadata().is_err()
    {
        // The agent can write `id` itself, so no approval of the owner follows it.
        let approvals = HashMap::new();
        let busy =
            storage.rename_agent(space_id, old, agent_id, &before.name, &approvals, || Ok(()))?;
        if let Some(busy) = busy {
            return Err(SaveAgentError::Busy(busy));
        }
        let is_main = read_space_yaml(root)?.main_agent == *old;
        let workflows = renamed_workflows(root, old, agent_id);
        changed.extend(rename_in_files(root, old, agent_id, is_main, &workflows)?);
        replace_id(&mut after.delegates, old, Some(agent_id));
    }

    let is_new_name = after.name != before.name.trim();
    let free = free_name_in_space(storage, root, space_id, &after.name, Some(agent_id));
    let (free_id, free_name) = match free {
        Ok((id, name)) if is_new_name || name == after.name => (id, name),
        Err(e) if is_new_name => return Err(SaveAgentError::Invalid(e.to_string())),
        _ => (agent_id.clone(), after.name.clone()),
    };
    if free_id == *agent_id {
        after.name = free_name;
    } else {
        let is_main = read_space_yaml(root)
            .map_err(|e| SaveAgentError::Invalid(format!("invalid space.yaml: {e}")))?
            .main_agent
            == *agent_id;
        let workflows = renamed_workflows(root, agent_id, &free_id);
        let folder = agents.join(agent_id.as_str());
        let free_folder = agents.join(free_id.as_str());
        let busy = storage
            .rename_agent(
                space_id,
                agent_id,
                &free_id,
                &free_name,
                &hashes(&workflows),
                || {
                    std::fs::rename(&folder, &free_folder)?;
                    // Without power the move must not be lost once the rows have the new id.
                    let _ = std::fs::File::open(&agents).and_then(|agents| agents.sync_all());
                    Ok(())
                },
            )
            .inspect_err(|_| {
                // The commit failed after the folder had moved.
                if !folder.exists() {
                    let _ = std::fs::rename(&free_folder, &folder);
                }
            })
            .context("the agent was not renamed")?;
        match busy {
            Some(busy) if is_new_name => return Err(SaveAgentError::Busy(busy)),
            Some(_) => {}
            None => {
                let files = rename_in_files(root, agent_id, &free_id, is_main, &workflows)?;
                changed.extend(files);
                changed.push(format!("agents/{agent_id}"));
                replace_id(&mut after.delegates, agent_id, Some(&free_id));
                after.name = free_name;
                id = free_id;
            }
        }
    }

    after.id = id.clone();
    let folder = agents.join(id.as_str());
    if let Some(soul) = soul {
        atomic_write(&folder.join("SOUL.md"), soul.as_bytes()).map_err(anyhow::Error::from)?;
    }
    let yaml = serde_yaml::to_string(&after).map_err(anyhow::Error::from)?;
    atomic_write(&folder.join("agent.yaml"), yaml.as_bytes()).map_err(anyhow::Error::from)?;
    changed.push(format!("agents/{id}"));
    let _ = storage.sync_space_agents(space_id, &[(id.clone(), after.name.clone())]);

    let purpose = if id == *agent_id {
        format!("Update agent {}", after.name)
    } else {
        format!("Rename agent {} to {}", before.name, after.name)
    };
    let changed: Vec<&str> = changed.iter().map(String::as_str).collect();
    let _ = checkpoint_space(root, "user", &purpose, Some(&changed));
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn free(name: &str, own: Option<&str>, taken: &[&str]) -> (String, String) {
        let own = own.map(AgentId::from);
        let is_taken = |id: &AgentId| Ok(taken.contains(&id.as_str()));
        let (id, name) = free_agent_name(name, own.as_ref(), is_taken).unwrap();
        (id.to_string(), name)
    }

    fn pair(id: &str, name: &str) -> (String, String) {
        (id.to_string(), name.to_string())
    }

    #[test]
    fn a_name_whose_id_is_taken_gets_a_number() {
        assert_eq!(free("Nexo", None, &[]), pair("nexo", "Nexo"));
        assert_eq!(free("Nexo", None, &["nexo"]), pair("nexo-2", "Nexo 2"));
        assert_eq!(
            free("Nexo", Some("brain"), &["nexo", "nexo-2"]),
            pair("nexo-3", "Nexo 3")
        );
    }

    #[test]
    fn the_own_id_of_an_agent_is_not_taken() {
        let taken = ["nexo", "nexo-2"];
        assert_eq!(
            free("Nexo 2", Some("nexo-2"), &taken),
            pair("nexo-2", "Nexo 2")
        );
        assert_eq!(free("NEXO", Some("nexo"), &taken), pair("nexo", "NEXO"));
        assert_eq!(free("Nexo", Some("Nexo"), &taken), pair("Nexo", "Nexo"));
    }

    #[test]
    fn a_name_without_ascii_letters_keeps_the_id() {
        assert_eq!(free("星", Some("brain"), &["brain"]), pair("brain", "星"));
        assert!(free("星", None, &[]).0.starts_with("item-"));
    }

    #[test]
    fn owner_is_no_name_for_an_agent() {
        let err = free_agent_name("Owner", Some(&"ada".into()), |_| Ok(false)).unwrap_err();
        assert!(err.to_string().contains("Choose another name"));
    }
}
