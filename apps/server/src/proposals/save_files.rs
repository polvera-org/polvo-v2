use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use serde_json::json;
use tracing::warn;

use super::save_rules::FROM_OUTSIDE;
use super::workcopy::{Files, WorkingCopy, copy_file, files_in, join, path_in_space, same_files};
use crate::spaces::git::checkpoint_space;
use crate::spaces::lock::lock_agent_files;
use crate::storage::Storage;
use crate::types::{AgentFileItem, EventEnvelope};

const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 20 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnEnd {
    Succeeded,
    /// Failed, cancelled or cut off by a crash. Skill changes and deletions may be half done.
    Unfinished,
    /// The agent may still write, so Polvo must not read its files yet.
    SandboxStillRunning,
}

/// Save what the agent changed, then tell open chats. Runtimes call this after the sandbox has
/// stopped and before they report the end of the run.
pub async fn save_after_turn(
    storage: Storage,
    space_root: PathBuf,
    copy: WorkingCopy,
    end: TurnEnd,
) {
    let saved = tokio::task::spawn_blocking(move || {
        for event in save_working_copy(&storage, &space_root, &copy, end) {
            storage.event_streams.publish(event);
        }
    });
    if let Err(err) = saved.await {
        warn!(error = %err, "saving the agent's files stopped early");
    }
}

/// Compare `self/` with `base/` and save the difference to the space. Returns the recorded events.
pub fn save_working_copy(
    storage: &Storage,
    space_root: &Path,
    copy: &WorkingCopy,
    end: TurnEnd,
) -> Vec<EventEnvelope> {
    let mut save = Save {
        storage,
        space_root,
        copy,
        finished: end == TurnEnd::Succeeded,
        outside: false,
        keep_copy: false,
        total_bytes: 0,
        items: Vec::new(),
        events: Vec::new(),
        written: Vec::new(),
        added_skills: Vec::new(),
        removed_skills: Vec::new(),
    };
    if end == TurnEnd::SandboxStillRunning {
        let reason = "The sandbox did not stop in time. Polvo saves the files at its next start.";
        save.not_saved("other", "self", reason.to_string(), None);
    } else {
        if let Err(err) = save.run() {
            save.failed("other", "self", &err);
        }
        let cleaned = if save.keep_copy {
            std::fs::remove_file(copy.turn_file())
        } else {
            std::fs::remove_dir_all(&copy.dir)
        };
        if let Err(err) = cleaned {
            warn!(path = %copy.dir.display(), error = %err, "the working copy was not cleaned up");
        }
    }
    save.record_items();
    save.events
}

pub(super) enum Outcome {
    Unchanged,
    Done(&'static str),
    Draft(String),
    Refused(&'static str),
}

pub(super) struct Save<'a> {
    pub(super) storage: &'a Storage,
    pub(super) space_root: &'a Path,
    pub(super) copy: &'a WorkingCopy,
    pub(super) finished: bool,
    outside: bool,
    keep_copy: bool,
    total_bytes: u64,
    items: Vec<AgentFileItem>,
    pub(super) events: Vec<EventEnvelope>,
    pub(super) written: Vec<String>,
    pub(super) added_skills: Vec<String>,
    pub(super) removed_skills: Vec<String>,
}

impl Save<'_> {
    fn run(&mut self) -> Result<()> {
        let _guard = lock_agent_files(self.space_root);
        let live_yaml = self.live_path(&self.agent_path("agent.yaml"))?;
        if !live_yaml.is_file() {
            bail!("The agent no longer exists.");
        }
        self.outside = self.in_outside_chat()?;
        let base = files_in(&self.copy.base_dir())?.files;
        let listing = files_in(&self.copy.self_dir())?;
        let mut mine = listing.files;
        for skipped in listing.skipped {
            // Something the agent hid behind a link is not something it deleted.
            for (rel, file) in &base {
                if *rel == skipped || rel.starts_with(&format!("{skipped}/")) {
                    mine.insert(rel.clone(), file.clone());
                }
            }
            let reason = "Links, special files and .git are never saved.".to_string();
            self.not_saved(kind_of(&skipped), &skipped, reason, None);
        }

        if self.outside && changes_owner_only(&mine, &base)? {
            // The turn may have moved a draft to where it cannot write. The draft is then all
            // that is left of the text.
            for (rel, file) in base.iter().filter(|(rel, _)| rel.starts_with("drafts/")) {
                mine.entry(rel.clone()).or_insert_with(|| file.clone());
            }
        }

        let yaml_changed = !same_files(&files_in(&live_yaml)?.files, &part(&base, "agent.yaml"))?;
        let paths: BTreeSet<String> = mine.keys().chain(base.keys()).map(|p| unit_of(p)).collect();
        let (identity, mut rest): (Vec<_>, Vec<_>) =
            paths.iter().partition(|path| kind_of(path) == "identity");
        // Deletions first: after `a.md` was renamed to `A.md`, both names are one file on a disk
        // that ignores letter case.
        rest.sort_by_key(|path| !part(&mine, path).is_empty());
        for path in rest {
            let (mine, base) = (part(&mine, path), part(&base, path));
            match kind_of(path) {
                "skill" => self.save_unit(path, &mine, &base, Self::skill),
                "memory" => self.save_unit(path, &mine, &base, Self::file),
                _ if path.starts_with("drafts/") || path.starts_with("deliverables/") => {
                    self.save_unit(path, &mine, &base, Self::file)
                }
                _ => self.save_unit(path, &mine, &base, Self::other),
            }
        }
        if let Err(err) = self.assign_skills() {
            self.failed("identity", "agent.yaml", &err);
        }
        for path in identity {
            let (mine, base) = (part(&mine, path), part(&base, path));
            self.save_unit(path, &mine, &base, |save, path, mine, base| {
                save.identity(path, mine, base, yaml_changed)
            });
        }

        let written: Vec<&str> = self.written.iter().map(String::as_str).collect();
        if !written.is_empty() {
            let agent = &self.copy.agent_id;
            let _ = checkpoint_space(
                self.space_root,
                agent.as_str(),
                &format!("Save the files {agent} changed"),
                Some(&written),
            );
        }
        Ok(())
    }

    fn save_unit(
        &mut self,
        path: &str,
        mine: &Files,
        base: &Files,
        decide: impl FnOnce(&mut Self, &str, &Files, &Files) -> Result<Outcome>,
    ) {
        let kind = kind_of(path);
        let result = (|| {
            let half_done = mine.is_empty() && !self.finished;
            if half_done || same_files(mine, base)? {
                return Ok(());
            }
            // The agent would get a draft back in a chat of the owner's, and put it in place there.
            let refused = self.outside && is_owner_only(path, mine);
            let has_own_place = kind == "memory" || path.starts_with("deliverables/");
            if refused && !has_own_place {
                self.refused_from_outside(kind, path, mine);
                return Ok(());
            }
            self.check_size(mine)?;
            match decide(self, path, mine, base)? {
                Outcome::Unchanged => {}
                // Most turns add to the log, so the chat does not repeat it each time.
                Outcome::Done("saved") if path.starts_with("log/") => {}
                Outcome::Done(action) => self.items.push(AgentFileItem {
                    kind: kind.to_string(),
                    action: action.to_string(),
                    path: path.to_string(),
                    reason: None,
                    draft: None,
                }),
                Outcome::Draft(_) if refused => self.refused_from_outside(kind, path, mine),
                Outcome::Draft(reason) => {
                    let draft = self.draft(path, mine)?;
                    self.not_saved(kind, path, reason, Some(draft));
                }
                Outcome::Refused(reason) => self.not_saved(kind, path, reason.to_string(), None),
            }
            Ok(())
        })();
        if let Err(err) = result {
            self.failed(kind, path, &err);
        }
    }

    fn check_size(&mut self, files: &Files) -> Result<()> {
        let mut unit = 0;
        for file in files.values() {
            let size = file.metadata()?.len();
            unit += size;
            if size > MAX_FILE_BYTES || self.total_bytes + unit > MAX_TOTAL_BYTES {
                bail!("The changes are over the limit of 5 MiB per file and 20 MiB per turn.");
            }
        }
        self.total_bytes += unit;
        Ok(())
    }

    /// Keep the agent's version where the owner and the agent can see it. An earlier draft stays.
    fn draft(&mut self, path: &str, files: &Files) -> Result<String> {
        let path = path.strip_prefix("drafts/").unwrap_or(path);
        let mut target = self.agent_path(&format!("drafts/{path}"));
        let mut number = 2;
        loop {
            let live_path = self.live_path(&target)?;
            if !live_path.exists() || same_files(&files_in(&live_path)?.files, files)? {
                self.copy_in(files, &target)?;
                return Ok(target);
            }
            target = self.agent_path(&format!("drafts/{number}/{path}"));
            number += 1;
        }
    }

    pub(super) fn copy_in(&mut self, files: &Files, target: &str) -> Result<()> {
        for (rel, from) in files {
            copy_file(from, &self.live_path(&join(target, rel))?)?;
        }
        self.written.push(target.to_string());
        Ok(())
    }

    pub(super) fn agent_path(&self, rel: &str) -> String {
        format!("agents/{}/{rel}", self.copy.agent_id)
    }

    pub(super) fn live_path(&self, rel: &str) -> Result<PathBuf> {
        path_in_space(self.space_root, rel)
    }

    fn failed(&mut self, kind: &str, path: &str, err: &anyhow::Error) {
        self.keep_copy = true;
        let kept = self.copy.self_dir();
        let err = err.to_string();
        let reason = format!(
            "{}. The agent's files are in {}.",
            err.trim_end_matches('.'),
            kept.display()
        );
        self.not_saved(kind, path, reason, None);
    }

    fn not_saved(&mut self, kind: &str, path: &str, reason: String, draft: Option<String>) {
        self.items.push(AgentFileItem {
            kind: kind.to_string(),
            action: "not_saved".to_string(),
            path: path.to_string(),
            reason: Some(reason),
            draft,
        });
    }

    fn refused_from_outside(&mut self, kind: &str, path: &str, mine: &Files) {
        let is_folder = !mine.is_empty() && !mine.contains_key("");
        let whole = if is_folder {
            " Nothing in this folder was saved."
        } else {
            ""
        };
        self.not_saved(kind, path, format!("{FROM_OUTSIDE}{whole}"), None);
    }

    fn record_items(&mut self) {
        if self.items.is_empty() {
            return;
        }
        let recorded = self.storage.record_simple_event(
            &self.copy.space_id,
            &self.copy.thread_id,
            Some(&self.copy.run_id),
            "agent_files.synced",
            &json!({ "agent_id": self.copy.agent_id, "items": self.items }),
        );
        match recorded {
            Ok(event) => self.events.push(event),
            Err(err) => warn!(
                run_id = %self.copy.run_id,
                error = %err,
                items = ?self.items,
                "the result of saving the agent's files was not recorded"
            ),
        }
    }
}

pub(super) fn kind_of(path: &str) -> &'static str {
    match path.split('/').collect::<Vec<_>>().as_slice() {
        ["SOUL.md" | "agent.yaml"] => "identity",
        ["MEMORY.md"] => "memory",
        ["memory" | "log", .., name] if name.ends_with(".md") => "memory",
        ["skills", _, ..] => "skill",
        _ => "other",
    }
}

/// Whether the unit is an identity file or a skill, or a draft of one, going by its names. Only a
/// chat of the owner's changes these. A disk may ignore letter case.
fn is_owner_only(unit: &str, files: &Files) -> bool {
    let is = |name: &str, other: &str| name.eq_ignore_ascii_case(other);
    let owner_only = |path: &str| {
        // `drafts/skills/…` and `drafts/2/skills/…` are drafts of `skills/…`.
        let mut place = path
            .split('/')
            .skip_while(|part| *part == "drafts" || part.parse::<u32>().is_ok());
        place.next().is_some_and(|folder| is(folder, "skills"))
            || path
                .split('/')
                .any(|name| is(name, "SOUL.md") || is(name, "agent.yaml") || is(name, "SKILL.md"))
    };
    owner_only(unit) || files.keys().any(|rel| owner_only(&join(unit, rel)))
}

fn changes_owner_only(mine: &Files, base: &Files) -> Result<bool> {
    for path in mine.keys() {
        if is_owner_only(path, &Files::new()) && !same_files(&part(mine, path), &part(base, path))?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// What is saved as one thing: a skill folder, a draft, a deliverable, a note, a file, or another
/// folder.
fn unit_of(path: &str) -> String {
    match path.split('/').collect::<Vec<_>>().as_slice() {
        ["drafts" | "deliverables", ..] => path.to_string(),
        ["skills", name, ..] => format!("skills/{name}"),
        // A folder that took the place of a note is one thing with it.
        parts @ ["memory" | "log", ..] => {
            let note = parts.iter().position(|part| part.ends_with(".md"));
            parts[..note.map_or(parts.len(), |at| at + 1)].join("/")
        }
        parts => parts[0].to_string(),
    }
}

/// The files of one unit, by their path inside it.
fn part(files: &Files, unit: &str) -> Files {
    files
        .iter()
        .filter_map(|(rel, file)| {
            let inside = rel.strip_prefix(unit)?;
            let inside = match inside {
                "" => "",
                _ => inside.strip_prefix('/')?,
            };
            Some((inside.to_string(), file.clone()))
        })
        .collect()
}
