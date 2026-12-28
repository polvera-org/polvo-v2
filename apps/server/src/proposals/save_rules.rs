//! What Polvo does with each kind of change an agent made to its files.

use std::path::Path;

use anyhow::Result;

use super::create::{
    ProposeFileInput, ProposeIdentityRequest, create_identity_proposal, record_proposal_created,
};
use super::identity::reject_unsafe_bytes;
use super::memory::merge_unambiguous;
use super::save_files::{Outcome, Save, kind_of};
use super::workcopy::{Files, files_in, same_files};
use crate::spaces::schema::{AgentYaml, atomic_write, sha256_hex, slugify_id};
use crate::spaces::snapshot::skill_folder_name;
use crate::types::{ProposalRecord, ProposalState};

const CHANGED_MEANWHILE: &str = "It was changed elsewhere while the agent worked.";
pub(super) const FROM_OUTSIDE: &str = "A chat with a message from outside cannot change SOUL.md or agent.yaml, or leave a draft of them. Ask for the change in a chat of your own.";

/// Removes the file and the folders this leaves empty, up to `root`.
fn remove_with_empty_folders(file: &Path, root: &Path) -> Result<()> {
    std::fs::remove_file(file)?;
    for dir in file.ancestors().skip(1).take_while(|dir| *dir != root) {
        if std::fs::remove_dir(dir).is_err() {
            break;
        }
    }
    Ok(())
}

/// The lines that both texts start with.
fn same_start((a, b): (&str, &str)) -> String {
    a.split_inclusive('\n')
        .zip(b.split_inclusive('\n'))
        .take_while(|(a, b)| a == b)
        .map(|(line, _)| line)
        .collect()
}

impl Save<'_> {
    /// A memory file, a deliverable or an existing draft.
    pub(super) fn file(&mut self, path: &str, mine: &Files, base: &Files) -> Result<Outcome> {
        let target = self.agent_path(path);
        let live_path = self.live_path(&target)?;
        let live = files_in(&live_path)?.files;
        let unchanged = same_files(&live, base)?;
        let Some(my_file) = mine.get("") else {
            if !mine.is_empty() {
                let what = match path.split('/').next() {
                    Some("deliverables") => "A deliverable",
                    Some("drafts") => "A draft",
                    _ => "A memory file",
                };
                return Ok(Outcome::Draft(format!("{what} cannot be a folder.")));
            }
            return Ok(match (self.finished, unchanged) {
                (true, true) => {
                    let agent_dir = self.live_path(&format!("agents/{}", self.copy.agent_id))?;
                    remove_with_empty_folders(&live_path, &agent_dir)?;
                    self.written.push(target);
                    Outcome::Done("deleted")
                }
                (true, false) if !live.is_empty() => Outcome::Refused(
                    "It was changed elsewhere while the agent worked, so it stays.",
                ),
                _ => Outcome::Unchanged,
            });
        };
        if kind_of(path) == "memory"
            && let Err(err) = reject_unsafe_bytes(&std::fs::read(my_file)?)
        {
            return Ok(Outcome::Draft(err.to_string()));
        }
        if unchanged || same_files(&live, mine)? {
            self.copy_in(mine, &target)?;
            return Ok(Outcome::Done("saved"));
        }
        let text = |files: &Files| std::fs::read_to_string(files.get("")?).ok();
        let (live_text, my_text) = (text(&live), text(mine));
        let base_text = if base.is_empty() && path.starts_with("log/") {
            // Two chats began the log of the same day.
            live_text.as_deref().zip(my_text.as_deref()).map(same_start)
        } else {
            text(base)
        };
        if let (Some(base), Some(live), Some(mine)) = (base_text, live_text, my_text)
            && let Some(merged) = merge_unambiguous(&base, &live, &mine)
        {
            atomic_write(&live_path, merged.as_bytes())?;
            self.written.push(target);
            return Ok(Outcome::Done("saved"));
        }
        Ok(Outcome::Draft(CHANGED_MEANWHILE.to_string()))
    }

    pub(super) fn other(&mut self, _: &str, mine: &Files, _: &Files) -> Result<Outcome> {
        Ok(match (mine.is_empty(), self.finished) {
            (true, true) => {
                Outcome::Refused("Only memory files, skills and deliverables can be deleted.")
            }
            (true, false) => Outcome::Unchanged,
            (false, _) => Outcome::Draft(
                "Only memory, skills, deliverables, SOUL.md and agent.yaml have a place here."
                    .to_string(),
            ),
        })
    }

    pub(super) fn skill(&mut self, path: &str, mine: &Files, base: &Files) -> Result<Outcome> {
        let name = path.strip_prefix("skills/").unwrap_or(path);
        if mine.is_empty() {
            if !self.finished {
                return Ok(Outcome::Unchanged);
            }
            self.removed_skills.push(name.to_string());
            return Ok(Outcome::Done("unassigned"));
        }
        let live_path = self.live_path(path)?;
        let is_new = base.is_empty();
        let reason = if !self.finished {
            "The turn did not finish, so the skill may be incomplete."
        } else if !mine.contains_key("SKILL.md") {
            "The folder has no SKILL.md."
        } else if is_new && slugify_id(name) != name {
            "A skill name can only have lowercase letters, numbers and hyphens."
        } else if is_new && live_path.exists() {
            "Another skill already has this name."
        } else if !is_new && !same_files(&files_in(&live_path)?.files, base)? {
            CHANGED_MEANWHILE
        } else {
            for rel in base.keys().filter(|rel| !mine.contains_key(*rel)) {
                remove_with_empty_folders(&live_path.join(rel), &live_path)?;
            }
            self.copy_in(mine, path)?;
            if is_new {
                self.added_skills.push(name.to_string());
            }
            return Ok(Outcome::Done(if is_new { "added" } else { "saved" }));
        };
        Ok(Outcome::Draft(reason.to_string()))
    }

    pub(super) fn identity(
        &mut self,
        path: &str,
        mine: &Files,
        base: &Files,
        yaml_changed: bool,
    ) -> Result<Outcome> {
        let Some(my_file) = mine.get("") else {
            return Ok(if self.finished {
                Outcome::Refused("Only the owner can delete this file.")
            } else {
                Outcome::Unchanged
            });
        };
        let live_path = self.live_path(&self.agent_path(path))?;
        let changed = if path == "agent.yaml" {
            yaml_changed
        } else {
            !same_files(&files_in(&live_path)?.files, base)?
        };
        if changed {
            return Ok(Outcome::Draft(CHANGED_MEANWHILE.to_string()));
        }
        let Ok(mut text) = std::fs::read_to_string(my_file) else {
            return Ok(Outcome::Draft("The file is not text.".to_string()));
        };
        let skills_changed = !self.added_skills.is_empty() || !self.removed_skills.is_empty();
        if path == "agent.yaml"
            && skills_changed
            && let Ok(mut yaml) = serde_yaml::from_str::<AgentYaml>(&text)
        {
            self.change_skills(&mut yaml);
            if yaml == serde_yaml::from_slice(&std::fs::read(&live_path)?)? {
                return Ok(Outcome::Unchanged);
            }
            text = serde_yaml::to_string(&yaml)?;
        }
        if self.in_outside_chat()? {
            return Ok(Outcome::Refused(FROM_OUTSIDE));
        }
        Ok(
            match self.propose(path, text, "Edited by the agent", None) {
                Ok(()) => Outcome::Done("proposed"),
                Err(err) => Outcome::Draft(err.to_string()),
            },
        )
    }

    /// A deleted chat counts as one: nobody can tell any more what was in it.
    pub(super) fn in_outside_chat(&self) -> Result<bool> {
        let chat = &self.copy.thread_id;
        Ok(self.storage.space_of_thread(chat)?.is_none()
            || self.storage.is_outside_chat(&self.copy.space_id, chat)?)
    }

    /// The new proposal belongs to this turn, or to the one that made `carried_on`.
    fn propose(
        &mut self,
        path: &str,
        content: String,
        reason: &str,
        carried_on: Option<&ProposalRecord>,
    ) -> Result<()> {
        let (thread_id, run_id) = match carried_on {
            Some(old) => (old.thread_id.as_ref(), old.run_id.as_ref()),
            None => (Some(&self.copy.thread_id), Some(&self.copy.run_id)),
        };
        let (proposal, created) = create_identity_proposal(&ProposeIdentityRequest {
            storage: self.storage,
            space_id: &self.copy.space_id,
            space_root: self.space_root,
            agent_id: &self.copy.agent_id,
            thread_id,
            run_id,
            reason,
            files: &[ProposeFileInput {
                path: path.to_string(),
                content,
            }],
        })?;
        if created {
            self.events
                .extend(record_proposal_created(self.storage, &proposal)?);
        }
        Ok(())
    }

    /// Write the agent's own skill changes to `agent.yaml`, and to the pending proposal for that
    /// file, which could not be applied any more otherwise. A chat with a message from outside
    /// proposes nothing, so there the proposal stays with the turn that made it.
    pub(super) fn assign_skills(&mut self) -> Result<()> {
        if self.added_skills.is_empty() && self.removed_skills.is_empty() {
            return Ok(());
        }
        let target = self.agent_path("agent.yaml");
        let live_path = self.live_path(&target)?;
        let before = std::fs::read(&live_path)?;
        let mut yaml: AgentYaml = serde_yaml::from_slice(&before)?;
        self.change_skills(&mut yaml);
        atomic_write(&live_path, serde_yaml::to_string(&yaml)?.as_bytes())?;
        self.written.push(target.clone());

        let pending =
            self.storage
                .list_proposals(&self.copy.space_id, Some(ProposalState::Pending), None)?;
        let before = sha256_hex(&before);
        let outside = self.in_outside_chat()?;
        for proposal in pending {
            for file in &proposal.files {
                if file.path == target && file.base_revision == before {
                    let mut yaml: AgentYaml = serde_yaml::from_str(&file.proposed_text)?;
                    self.change_skills(&mut yaml);
                    let text = serde_yaml::to_string(&yaml)?;
                    let carried_on = outside.then_some(&proposal);
                    self.propose("agent.yaml", text, &proposal.reason, carried_on)?;
                }
            }
        }
        Ok(())
    }

    fn change_skills(&self, yaml: &mut AgentYaml) {
        let changed = |skill: &String| {
            let name = skill_folder_name(skill);
            self.added_skills
                .iter()
                .chain(&self.removed_skills)
                .any(|s| s == name)
        };
        yaml.skills.retain(|skill| !changed(skill));
        yaml.skills.extend(self.added_skills.iter().cloned());
    }
}
