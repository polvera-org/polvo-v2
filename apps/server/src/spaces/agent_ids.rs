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
    AgentYaml, LoadedSpace, NAME_OF_THE_OWNER, agent_slug_of, atomic_write,
    load_and_validate_space, replace_id, slug_of, slugify_id,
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
    is_taken: impl Fn(&AgentId, &str) -> Result<bool>,
) -> Result<(AgentId, String)> {
    // No agent moves because accents count now: it keeps the id that its name gave without them.
    if let Some(own) = own
        && slug_of(name).is_some_and(|old| old.eq_ignore_ascii_case(own.as_str()))
    {
        return Ok((own.clone(), name.to_string()));
    }
    let Some(slug) = agent_slug_of(name).filter(|_| own.is_none() || slug_of(name).is_some())
    else {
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
        if !is_taken(&id, &free_name)? {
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
    free_agent_name(name, own, |id, name| {
        let agents = root.join("agents");
        // An agent made before accents counted can have this name under the shorter id.
        let namesake = slug_of(name)
            .filter(|old| own.is_none_or(|own| own.as_str() != old))
            .and_then(|old| std::fs::read_to_string(agents.join(old).join("agent.yaml")).ok())
            .and_then(|raw| serde_yaml::from_str::<AgentYaml>(&raw).ok())
            .is_some_and(|yaml| yaml.name.to_lowercase() == name.to_lowercase());
        let folder = agents.join(id.as_str());
        Ok(namesake || folder.symlink_metadata().is_ok() || storage.has_agent_row(space_id, id)?)
    })
}

/// Reads the space and gives each of its agents a row, which a chat needs. It waits for a rename
/// to end, so it brings no old id back, and first finishes one that a crash cut short.
pub fn load_with_agent_rows(
    storage: &Storage,
    root: &Path,
    space_id: &SpaceId,
) -> Result<LoadedSpace> {
    let _files = lock_agent_files(root);
    finish_cut_renames(storage, root, space_id);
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

/// Finishes every rename that began and did not end. A folder that was moved by hand to the id that
/// its name gives looks the same, and its chats follow it. One moved elsewhere stays as it is, and so
/// does an agent of an older version, which has its own id.
fn finish_cut_renames(storage: &Storage, root: &Path, space_id: &SpaceId) {
    let folders = std::fs::read_dir(root.join("agents")).into_iter().flatten();
    for entry in folders.flatten() {
        // A link could lead to a folder outside the space.
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let Ok(id) = entry.file_name().into_string() else {
            continue;
        };
        let Some(yaml) = std::fs::read_to_string(entry.path().join("agent.yaml"))
            .ok()
            .and_then(|raw| serde_yaml::from_str::<AgentYaml>(&raw).ok())
        else {
            continue;
        };
        let gives_id = |slug: Option<String>| slug.as_ref() == Some(&id);
        if !gives_id(agent_slug_of(&yaml.name)) && !gives_id(slug_of(&yaml.name)) {
            continue;
        }
        let id = AgentId::from(id);
        let Some(old) = id_before_rename(root, space_id, &id, &yaml) else {
            continue;
        };
        match finish_rename(storage, root, space_id, &old, &id, &yaml) {
            Ok(None) => {}
            Ok(Some(busy)) => warn!(%space_id, %old, %id, ?busy, "a rename waits to be finished"),
            Err(err) => warn!(%space_id, %old, %id, "a rename was not finished: {err:#}"),
        }
    }
}

/// The id that the agent in the folder `agent_id` had, if its rename did not end. `agent.yaml` is
/// the last file that gets the new id, so until then it has one whose folder is gone. With that
/// folder there, this one is a copy of it.
fn id_before_rename(
    root: &Path,
    space_id: &SpaceId,
    agent_id: &AgentId,
    yaml: &AgentYaml,
) -> Option<AgentId> {
    let old = yaml.id.without_space(space_id);
    let is_cut = slug_of(old.as_str()).is_some()
        && old.as_str() != "owner"
        && old != agent_id.without_space(space_id)
        && (root.join("agents").join(old.as_str()))
            .symlink_metadata()
            .is_err();
    is_cut.then_some(old)
}

/// Does what is left of a rename after the folder moved, whatever part of it was done before.
fn finish_rename(
    storage: &Storage,
    root: &Path,
    space_id: &SpaceId,
    old: &AgentId,
    agent_id: &AgentId,
    yaml: &AgentYaml,
) -> Result<Option<AgentBusy>> {
    // The agent can write `id` itself, so no approval of the owner follows it.
    let approvals = HashMap::new();
    let busy = storage.rename_agent(space_id, old, agent_id, &yaml.name, &approvals, || Ok(()))?;
    if busy.is_some() {
        return Ok(busy);
    }
    let is_main = read_space_yaml(root)?.main_agent == *old;
    let workflows = renamed_workflows(root, old, agent_id);
    let mut changed = Vec::new();
    let written = rename_in_files(root, old, agent_id, is_main, &workflows, &mut changed);
    let purpose = format!("Rename agent {old} to {}", yaml.name);
    let commit = |changed: &[String]| {
        let changed: Vec<&str> = changed.iter().map(String::as_str).collect();
        let _ = checkpoint_space(root, "user", &purpose, Some(&changed));
    };
    // The files that are written name the new id, so its folder goes with them.
    changed.extend([format!("agents/{old}"), format!("agents/{agent_id}")]);
    if let Err(err) = written {
        commit(&changed);
        return Err(err);
    }
    let mut yaml = yaml.clone();
    yaml.id = agent_id.clone();
    replace_id(&mut yaml.delegates, old, Some(agent_id));
    write_agent_yaml(&root.join("agents").join(agent_id.as_str()), &yaml)?;
    commit(&changed);
    Ok(None)
}

fn write_agent_yaml(folder: &Path, yaml: &AgentYaml) -> Result<()> {
    let text = serde_yaml::to_string(yaml)?;
    Ok(atomic_write(&folder.join("agent.yaml"), text.as_bytes())?)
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

    let is_new_name = after.name != before.name.trim();
    // Files that cannot be written now do not keep the agent from its settings: `agent.yaml` keeps
    // this id, and the next open or save goes on.
    let mut unfinished = None;
    if let Some(old) = id_before_rename(root, space_id, agent_id, before) {
        match finish_rename(storage, root, space_id, &old, agent_id, before) {
            Ok(None) => replace_id(&mut after.delegates, &old, Some(agent_id)),
            Ok(Some(busy)) => return Err(SaveAgentError::Busy(busy)),
            Err(err) if is_new_name => return Err(err.into()),
            Err(err) => {
                warn!(%space_id, %old, %agent_id, "a rename was not finished: {err:#}");
                unfinished = Some(old);
            }
        }
    }

    let free = free_name_in_space(storage, root, space_id, &after.name, Some(agent_id));
    let (free_id, free_name) = match free {
        _ if unfinished.is_some() => (agent_id.clone(), after.name.clone()),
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
        let yaml_path = folder.join("agent.yaml");
        let yaml_now = std::fs::read(&yaml_path).map_err(anyhow::Error::from)?;
        // With the new name and the old id, the file says that the rename is not finished.
        let mut begun = after.clone();
        begun.id = agent_id.clone();
        begun.name = free_name.clone();
        let busy = storage
            .rename_agent(
                space_id,
                agent_id,
                &free_id,
                &free_name,
                &hashes(&workflows),
                || {
                    write_agent_yaml(&folder, &begun).map_err(std::io::Error::other)?;
                    std::fs::File::open(&yaml_path)?.sync_all()?;
                    std::fs::rename(&folder, &free_folder)?;
                    // Without power neither may be lost once the rows have the new id.
                    for changed in [&free_folder, &agents] {
                        let _ = std::fs::File::open(changed).and_then(|dir| dir.sync_all());
                    }
                    Ok(())
                },
            )
            .inspect_err(|_| {
                // The commit failed after the folder had moved.
                if !folder.exists() {
                    let _ = std::fs::rename(&free_folder, &folder);
                }
                // Writing would make the folder anew if it could not be moved back.
                if folder.exists() {
                    let _ = atomic_write(&yaml_path, &yaml_now);
                }
            })
            .context("the agent was not renamed")?;
        match busy {
            Some(busy) if is_new_name => return Err(SaveAgentError::Busy(busy)),
            Some(_) => {}
            None => {
                let written =
                    rename_in_files(root, agent_id, &free_id, is_main, &workflows, &mut changed);
                if let Err(err) = written {
                    warn!(%space_id, %agent_id, %free_id, "a rename was not finished: {err:#}");
                    unfinished = Some(agent_id.clone());
                }
                changed.push(format!("agents/{agent_id}"));
                replace_id(&mut after.delegates, agent_id, Some(&free_id));
                after.name = free_name;
                id = free_id;
            }
        }
    }

    after.id = unfinished.unwrap_or_else(|| id.clone());
    let folder = agents.join(id.as_str());
    if let Some(soul) = soul {
        atomic_write(&folder.join("SOUL.md"), soul.as_bytes()).map_err(anyhow::Error::from)?;
    }
    write_agent_yaml(&folder, &after)?;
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
        let is_taken = |id: &AgentId, _: &str| Ok(taken.contains(&id.as_str()));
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
        let err = free_agent_name("Owner", Some(&"ada".into()), |_, _| Ok(false)).unwrap_err();
        assert!(err.to_string().contains("Choose another name"));
    }
}
