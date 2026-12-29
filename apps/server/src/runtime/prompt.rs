//! Puts the system prompt of a turn together, for every harness. The text is in `prompts/`.
use std::path::Path;

use sandcrab_sdk::MountMode;

use crate::chat_folders::GUEST_ATTACHMENTS;
use crate::proposals::MEMORY_MD_BYTES;
use crate::runtime::crab::TurnEnvironment;
use crate::runtime::turn_context::without_fences;
use crate::spaces::snapshot::ProjectMountSpec;
use crate::spaces::tasks::split_frontmatter;
use crate::types::{AgentDetail, AgentId, Arm, ArmState, OwnerProfile};
use crate::wiki::compact_wiki_map;

macro_rules! text {
    ($name:literal) => {
        include_str!(concat!("../../prompts/", $name, ".md"))
    };
}

pub const WITHOUT_SPACE: &str = text!("no-space");

/// Adds a text with each `{{name}}` filled in. It leaves out a line whose value is empty, and the
/// whole text if all values are.
fn add(prompt: &mut String, text: &str, values: &[(&str, &str)]) {
    if !values.is_empty() && values.iter().all(|(_, value)| value.trim().is_empty()) {
        return;
    }
    prompt.truncate(prompt.trim_end().len());
    if !prompt.is_empty() {
        prompt.push_str("\n\n");
    }
    for line in text.trim_end().lines() {
        if let Some(line) = fill(line, values) {
            prompt.push_str(&line);
            prompt.push('\n');
        }
    }
    prompt.truncate(prompt.trim_end().len());
}

/// Goes over the line once, so a value that has `{{` in it stays as it is.
fn fill(line: &str, values: &[(&str, &str)]) -> Option<String> {
    let mut filled = String::new();
    let mut rest = line;
    while let Some((before, after)) = rest.split_once("{{") {
        let Some((name, after)) = after.split_once("}}") else {
            break;
        };
        let value = values.iter().find(|(known, _)| *known == name);
        debug_assert!(value.is_some(), "the prompt has no value for {name:?}");
        let value = value.map(|(_, value)| value.trim_end()).unwrap_or_default();
        if value.is_empty() {
            return None;
        }
        filled.push_str(before);
        filled.push_str(value);
        rest = after;
    }
    filled.push_str(rest);
    Some(filled)
}

/// The block that goes with the message of a turn, also when there is nothing to tell: else an
/// earlier one would still count.
pub fn context_block(now: &str) -> String {
    let now = match without_fences(now.trim()) {
        now if now.is_empty() => "Nothing to report.".to_string(),
        now => now,
    };
    let mut block = String::new();
    add(&mut block, text!("context"), &[("now", &now)]);
    block
}

/// Text from elsewhere, as it is.
pub fn append_text(prompt: &mut String, text: &str) {
    add(prompt, "{{text}}", &[("text", text)]);
}

pub fn compose_space_system_prompt(soul_md: &str, memory_md: &str, is_main_agent: bool) -> String {
    let mut prompt = String::new();
    add(&mut prompt, text!("space"), &[]);
    if is_main_agent {
        add(&mut prompt, text!("main-agent"), &[]);
    }
    add(&mut prompt, text!("identity"), &[("soul", soul_md.trim())]);
    add(
        &mut prompt,
        text!("memory"),
        &[("memory", memory_md.trim())],
    );
    prompt
}

/// Who the agent works for. Adds nothing for an owner without a name and a language.
pub fn append_owner(prompt: &mut String, owner: &OwnerProfile) {
    let language = owner.language.map(|language| language.english_name());
    let values = [
        ("name", owner.name.as_str()),
        ("language", language.unwrap_or_default()),
    ];
    add(prompt, text!("owner"), &values);
}

pub fn append_computer(prompt: &mut String, env: &TurnEnvironment) {
    let mounts = &env.sandbox.mounts;
    let has = |folder: &str| mounts.iter().any(|m| m.guest_path == Path::new(folder));
    let kept: Vec<_> = mounts
        .iter()
        .filter(|mount| mount.mode == MountMode::ReadWrite)
        .filter(|mount| mount.guest_path != Path::new("/tmp"))
        .map(|mount| mount.guest_path.to_string_lossy())
        .collect();
    let leftovers = if has("/tmp") {
        "/tmp belongs to this chat, and no other chat or agent sees it. It stays between turns and is removed 5 minutes after the last one. \
Everything else is gone after your turn, such as running programs."
    } else {
        "Everything else is gone after your turn, such as /tmp and running programs."
    };
    let network = if env.sandbox.network {
        "The network is on."
    } else {
        "The network is off. Downloads, API calls, and Git fetch and push do not work. The owner can turn it on in the space settings."
    };
    let git = match env.git_host.as_deref() {
        Some("github.com") => "Git and gh are signed in to github.com.",
        Some(host) => {
            &format!("Git is signed in to {host}. gh is too, if that is a GitHub server.")
        }
        None => {
            "Git and gh are not signed in. The owner can add a Git account in Settings -> Credentials."
        }
    };
    let attachments = if has(GUEST_ATTACHMENTS) {
        GUEST_ATTACHMENTS
    } else {
        ""
    };
    let variables = env.credentials.iter().map(|line| format!("\n  - {line}"));
    let values: [(&str, &str); 7] = [
        ("start", &env.sandbox.default_cwd),
        ("folders", &kept.join(", ")),
        ("leftovers", leftovers),
        ("attachments", attachments),
        ("network", network),
        ("git", git),
        ("variables", &variables.collect::<String>()),
    ];
    add(prompt, text!("computer"), &values);
}

/// An arm's name can come from the computer itself, so it is quoted and escaped: it stays a name
/// on its own line, whatever it says. Adds nothing for a hub without arms.
pub fn append_arms(prompt: &mut String, arms: &[Arm]) {
    let arms = arms.iter().map(|arm| {
        let state = match arm.state {
            ArmState::Online => "online",
            ArmState::Offline => "offline",
            ArmState::NeedsUpdate => "needs an update",
        };
        format!("{:?}: {state}", arm.name)
    });
    add(prompt, text!("arms"), &[("arms", &list(arms))]);
}

/// `tests/turn_environment.rs` runs the commands for worktrees in a sandbox.
pub fn append_projects(prompt: &mut String, projects: &[ProjectMountSpec]) {
    let projects = projects
        .iter()
        .map(|project| format!("{}: {}", project.alias, project.host_path.display()));
    let projects = list(projects);
    add(prompt, text!("projects"), &[("projects", &projects)]);
    if !projects.is_empty() {
        add(prompt, text!("worktrees"), &[]);
    }
}

/// The agents that work in this agent's projects now.
pub fn append_others(prompt: &mut String, others: &[String]) {
    add(prompt, text!("others"), &[("others", &list(others))]);
}

/// `tests/tasks.rs` runs both commands. The one that lists tasks reads a file as `read_task` does.
pub fn append_tasks(prompt: &mut String, agent_id: &AgentId) {
    add(prompt, text!("tasks"), &[("agent_id", agent_id.as_str())]);
}

/// Only for a turn that has a working copy: without one, nothing in `/workspace/self` is saved.
pub fn append_own_files(prompt: &mut String, agent_id: &AgentId, self_dir: &Path) {
    let limit = MEMORY_MD_BYTES.to_string();
    let values = [("agent_id", agent_id.as_str()), ("limit", limit.as_str())];
    add(prompt, text!("own-files"), &values);
    append_text(prompt, &skills(self_dir));
}

/// The agent's skills, each with the `description` at the top of its SKILL.md. The agent's own
/// folder holds exactly the skills it is assigned.
fn skills(self_dir: &Path) -> String {
    let Ok(folders) = std::fs::read_dir(self_dir.join("skills")) else {
        return String::new();
    };
    let mut skills: Vec<(String, Option<String>)> = folders
        .flatten()
        .filter_map(|folder| {
            let text = std::fs::read(folder.path().join("SKILL.md")).ok()?;
            let name = folder.file_name().to_string_lossy().into_owned();
            Some((name, skill_description(&String::from_utf8_lossy(&text))))
        })
        .collect();
    if skills.is_empty() {
        return String::new();
    }
    skills.sort();
    let skills: Vec<String> = skills
        .into_iter()
        .map(|(name, description)| match description {
            Some(description) => format!("- {name}: {description}"),
            None => format!("- {name}"),
        })
        .collect();
    format!(
        "Your skills, each in /workspace/self/skills/<name>/SKILL.md:\n{}",
        skills.join("\n")
    )
}

/// On one line, and short: an agent writes its own skills, and this is in every prompt.
fn skill_description(skill_md: &str) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Top {
        description: Option<String>,
    }
    let top: Top = serde_yaml::from_str(split_frontmatter(skill_md).0).ok()?;
    let words: Vec<&str> = top.description.as_deref()?.split_whitespace().collect();
    let description: String = words.join(" ").chars().take(300).collect();
    (!description.is_empty()).then_some(description)
}

/// Tells the agent what its settings name but this turn does not have. A chat from outside is told
/// that there is something, and no names.
pub fn append_missing(prompt: &mut String, missing: &[String], outside: bool) {
    if outside && !missing.is_empty() {
        add(prompt, text!("missing-outside"), &[]);
        return;
    }
    add(prompt, text!("missing"), &[("missing", &list(missing))]);
}

/// The agent's identity files with a change that waits for the owner. The files are in the sandbox:
/// their text here would go with every message until the owner decides.
pub fn append_waiting(prompt: &mut String, files: &[String]) {
    add(prompt, text!("waiting"), &[("files", &files.join(", "))]);
}

/// For a chat with a message from outside, whose edit of an identity file or a skill is not kept.
pub fn append_proposes_nothing(prompt: &mut String) {
    add(prompt, text!("proposes-nothing"), &[]);
}

/// For a chat with a message from outside. In the block, since Claude Code keeps the system prompt
/// that a chat began with.
pub fn append_home_is_read_only(prompt: &mut String) {
    add(prompt, text!("home-read-only"), &[]);
}

pub fn append_team(prompt: &mut String, team: &[AgentDetail]) {
    let team = team.iter().map(|agent| {
        format!(
            "{}{}: {}, {}. Skills: {}. Projects: {}.",
            agent.id,
            if agent.is_main { " (you)" } else { "" },
            agent.name,
            agent.role,
            names(&agent.skills),
            names(&agent.projects)
        )
    });
    add(prompt, text!("team"), &[("team", &list(team))]);
}

fn names(list: &[String]) -> String {
    if list.is_empty() {
        "none".to_string()
    } else {
        list.join(", ")
    }
}

fn list(lines: impl IntoIterator<Item = impl std::fmt::Display>) -> String {
    lines
        .into_iter()
        .map(|line| format!("- {line}\n"))
        .collect()
}

pub fn append_wiki_launch_map(prompt: &mut String, wiki_dir: &Path) {
    if let Ok(map) = compact_wiki_map(wiki_dir, 24) {
        add(prompt, text!("wiki"), &[("map", &map)]);
    }
}

/// For a harness that gets Polvo's tools through MCP.
pub fn append_vendor_tools(prompt: &mut String) {
    add(prompt, text!("vendor-tools"), &[]);
}

#[cfg(test)]
mod tests {
    use super::{add, append_own_files};

    fn filled(text: &str, values: &[(&str, &str)]) -> String {
        let mut prompt = "Before.\n".to_string();
        add(&mut prompt, text, values);
        prompt
    }

    #[test]
    fn a_line_without_its_value_is_left_out_and_so_is_a_text_without_any() {
        let text = "## Owner\nCalled {{name}}.\nSpeaks {{language}}.\n";
        assert_eq!(
            filled(text, &[("name", "Ada"), ("language", "")]),
            "Before.\n\n## Owner\nCalled Ada."
        );
        assert_eq!(
            filled(text, &[("name", " "), ("language", "")]),
            "Before.\n"
        );
        assert_eq!(filled("Always {{.\n", &[]), "Before.\n\nAlways {{.");
    }

    #[test]
    fn a_value_is_never_filled_in_itself() {
        let values = [
            ("soul", "Write {{name}}\nand }} as they are."),
            ("name", "Ada"),
        ];
        assert_eq!(
            filled("{{soul}} {{name}}", &values),
            "Before.\n\nWrite {{name}}\nand }} as they are. Ada"
        );
    }

    #[test]
    fn the_prompt_lists_each_skill_with_its_description() {
        let dir = tempfile::tempdir().unwrap();
        let skill = |name: &str, text: &str| {
            let folder = dir.path().join("skills").join(name);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("SKILL.md"), text).unwrap();
        };
        let mut none = String::new();
        append_own_files(&mut none, &"ada".into(), dir.path());
        assert!(!none.contains("Your skills"));
        assert!(none.contains("](agents/ada/deliverables/"));

        skill(
            "slack",
            "---\nname: Slack\ndescription: >-\n  Post to Slack,\n  and read a thread.\n---\n# Slack\n",
        );
        std::fs::create_dir_all(dir.path().join("skills/notes")).unwrap();
        std::fs::write(
            dir.path().join("skills/notes/SKILL.md"),
            b"# Notes\nNot UTF-8: \xe9.\n",
        )
        .unwrap();
        std::fs::create_dir_all(dir.path().join("skills/empty")).unwrap();
        let mut prompt = String::new();
        append_own_files(&mut prompt, &"ada".into(), dir.path());
        assert!(prompt.ends_with(
            "Your skills, each in /workspace/self/skills/<name>/SKILL.md:\n- notes\n- slack: Post to Slack, and read a thread."
        ));
    }

    #[test]
    #[should_panic(expected = "no value for \"nmae\"")]
    fn a_misspelled_name_fails_in_tests() {
        filled("Called {{nmae}}.", &[("name", "Ada")]);
    }
}
