use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::events::EventHub;
use crate::runtime::Runtime;

use crate::proposals::{
    MemoryWriteOutcome, ProposeFileInput, ProposeIdentityRequest, create_identity_proposal_ex,
    record_proposal_created, write_memory_checked,
};
use crate::spaces::fs::{SpaceFsError, create_file, read_file};
use crate::spaces::git::checkpoint_space;
use crate::spaces::lock::lock_agent_files;
use crate::spaces::schema::{AgentYaml, atomic_write, slugify_id};
use crate::storage::Storage;
use crate::wiki::WikiIndexManager;

/// Result of executing a scoped Polvo caller tool (`ToolCallWaiting` -> `submit_tool_result`).
#[derive(Debug, Clone)]
pub struct ScopedToolOutcome {
    pub is_error: bool,
    pub output: Value,
}

#[derive(Clone, Default)]
pub struct ScopedToolExtras<'a> {
    pub storage: Option<&'a Storage>,
    pub thread_id: Option<&'a str>,
    pub run_id: Option<&'a str>,
    pub hub: Option<&'a EventHub>,
    pub runtime: Option<Arc<dyn Runtime>>,
}

/// Execute a validated Polvo caller tool inside the agent's space boundary:
/// - `write_memory`: direct RW to `MEMORY.md` or `memory/<note>.md`
/// - `create_skill`: creates `skills/<slug>/SKILL.md` and self-assigns to the caller
/// - `wiki_search` / `wiki_read`: shared wiki retrieval
/// - `edit_soul` / `edit_agent_config` / `edit_identity` / `propose_identity`: durable proposals
/// - `list_agents` / `create_agent`: main-agent team inspection and specialist creation
pub fn execute_scoped_tool(
    space_id: &str,
    space_root: &Path,
    agent_id: &str,
    wiki_index: &WikiIndexManager,
    tool_name: &str,
    input: &Value,
) -> ScopedToolOutcome {
    execute_scoped_tool_with(
        space_id,
        space_root,
        agent_id,
        wiki_index,
        tool_name,
        input,
        ScopedToolExtras::default(),
    )
}

pub fn execute_scoped_tool_with(
    space_id: &str,
    space_root: &Path,
    agent_id: &str,
    wiki_index: &WikiIndexManager,
    tool_name: &str,
    input: &Value,
    extras: ScopedToolExtras<'_>,
) -> ScopedToolOutcome {
    match tool_name {
        "write_memory" => handle_write_memory(space_id, space_root, agent_id, input),
        "create_skill" => handle_create_skill(space_id, space_root, agent_id, input),
        "wiki_search" => handle_wiki_search(space_id, space_root, wiki_index, input),
        "wiki_read" => handle_wiki_read(space_id, space_root, input),
        "edit_soul" => {
            handle_identity_tool(extras, space_id, space_root, agent_id, input, "SOUL.md")
        }
        "edit_agent_config" => {
            handle_identity_tool(extras, space_id, space_root, agent_id, input, "agent.yaml")
        }
        "edit_identity" | "propose_identity" => {
            handle_propose_identity(extras, space_id, space_root, agent_id, input)
        }
        "list_agents" => {
            crate::runtime::team_tools::handle_list_agents(space_id, space_root, agent_id)
        }
        "create_agent" => crate::runtime::team_tools::handle_create_agent(
            space_id, space_root, agent_id, input, extras,
        ),
        "submit_plan" => crate::runtime::plan_tools::handle_submit_plan(
            space_id, space_root, agent_id, input, extras,
        ),
        "delegate_task" => crate::runtime::plan_tools::handle_delegate_task(
            space_id, space_root, agent_id, input, extras,
        ),
        "revise_plan" => crate::runtime::plan_tools::handle_revise_plan(
            space_id, space_root, agent_id, input, extras,
        ),
        other => ScopedToolOutcome {
            is_error: true,
            output: json!({
                "error": "unknown_tool",
                "message": format!("Unknown Polvo caller tool '{other}'")
            }),
        },
    }
}

fn handle_write_memory(
    space_id: &str,
    space_root: &Path,
    agent_id: &str,
    input: &Value,
) -> ScopedToolOutcome {
    let note = input
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or("MEMORY.md")
        .trim();
    let content = match input.get("content").and_then(Value::as_str) {
        Some(c) => c,
        None => {
            return err_out("missing_content", "content is required");
        }
    };
    let expected = input.get("expected_revision").and_then(Value::as_str);
    match write_memory_checked(space_id, space_root, agent_id, note, content, expected) {
        MemoryWriteOutcome::Saved {
            path,
            revision,
            merged,
        } => ScopedToolOutcome {
            is_error: false,
            output: json!({
                "ok": true,
                "outcome": "saved",
                "path": path,
                "revision": revision,
                "merged": merged
            }),
        },
        MemoryWriteOutcome::NotSaved {
            reason,
            conflict_note,
        } => ScopedToolOutcome {
            is_error: true,
            output: json!({
                "ok": false,
                "outcome": "not_saved",
                "reason": reason,
                "conflict_note": conflict_note
            }),
        },
    }
}

fn handle_identity_tool(
    extras: ScopedToolExtras<'_>,
    space_id: &str,
    space_root: &Path,
    agent_id: &str,
    input: &Value,
    default_path: &str,
) -> ScopedToolOutcome {
    let content = match input.get("content").and_then(Value::as_str) {
        Some(c) => c,
        None => return err_out("missing_content", "content is required"),
    };
    let path = input
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or(default_path);
    let reason = input
        .get("reason")
        .and_then(Value::as_str)
        .unwrap_or("Agent proposed an identity change");
    propose_files(
        extras,
        space_id,
        space_root,
        agent_id,
        reason,
        &[ProposeFileInput {
            path: path.to_string(),
            content: content.to_string(),
        }],
    )
}

fn handle_propose_identity(
    extras: ScopedToolExtras<'_>,
    space_id: &str,
    space_root: &Path,
    agent_id: &str,
    input: &Value,
) -> ScopedToolOutcome {
    let reason = input
        .get("reason")
        .and_then(Value::as_str)
        .unwrap_or("Agent proposed an identity change");
    let mut files = Vec::new();
    if let Some(arr) = input.get("files").and_then(Value::as_array) {
        for item in arr {
            let path = item.get("path").and_then(Value::as_str).unwrap_or("");
            let content = item.get("content").and_then(Value::as_str).unwrap_or("");
            files.push(ProposeFileInput {
                path: path.to_string(),
                content: content.to_string(),
            });
        }
    } else if let Some(content) = input.get("content").and_then(Value::as_str) {
        let path = input
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or("SOUL.md");
        files.push(ProposeFileInput {
            path: path.to_string(),
            content: content.to_string(),
        });
    }
    if files.is_empty() {
        return err_out("missing_files", "files or content is required");
    }
    propose_files(extras, space_id, space_root, agent_id, reason, &files)
}

fn propose_files(
    extras: ScopedToolExtras<'_>,
    space_id: &str,
    space_root: &Path,
    agent_id: &str,
    reason: &str,
    files: &[ProposeFileInput],
) -> ScopedToolOutcome {
    let Some(storage) = extras.storage else {
        return err_out(
            "proposals_unavailable",
            "Identity proposals require operational storage",
        );
    };
    match create_identity_proposal_ex(&ProposeIdentityRequest {
        storage,
        space_id,
        space_root,
        agent_id,
        thread_id: extras.thread_id,
        run_id: extras.run_id,
        reason,
        files,
    }) {
        Ok((proposal, created)) => {
            if created {
                let _ = record_proposal_created(storage, &proposal);
            }
            ScopedToolOutcome {
                is_error: false,
                output: json!({
                    "ok": true,
                    "outcome": "proposed",
                    "proposal_id": proposal.id,
                    "state": proposal.state.as_str(),
                    "requested_access": proposal.requested_access,
                    "message": "Identity change is staged as a proposal and does not affect live tools or grants until the owner applies it."
                }),
            }
        }
        Err(e) => err_out("not_saved", &e.to_string()),
    }
}

fn handle_create_skill(
    space_id: &str,
    space_root: &Path,
    agent_id: &str,
    input: &Value,
) -> ScopedToolOutcome {
    let name = input
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let description = input
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let body = input
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();

    if name.is_empty() || body.is_empty() {
        return err_out(
            "invalid_skill",
            "Both 'name' and 'body' are required to create a skill",
        );
    }

    let slug = slugify_id(name);
    let skill_rel = format!("{slug}/SKILL.md");
    let skill_markdown = format!(
        "---\nname: {name}\ndescription: {}\n---\n\n{body}\n",
        if description.is_empty() {
            name
        } else {
            description
        }
    );

    let _guard = lock_agent_files(space_root);
    let empty_bindings = std::collections::HashMap::new();
    let saved = match create_file(
        space_id,
        space_root,
        &empty_bindings,
        "skills",
        &skill_rel,
        &skill_markdown,
    ) {
        Ok(s) => s,
        Err(SpaceFsError::AlreadyExists) => {
            return err_out(
                "skill_exists",
                &format!(
                    "Skill '{slug}' already exists; overwriting existing skills is not permitted."
                ),
            );
        }
        Err(e) => return err_out("create_skill_failed", &e.to_string()),
    };

    let agent_yaml_path = space_root.join("agents").join(agent_id).join("agent.yaml");
    if let Ok(raw) = std::fs::read_to_string(&agent_yaml_path) {
        if let Ok(mut ay) = serde_yaml::from_str::<AgentYaml>(&raw) {
            if !ay.skills.iter().any(|s| s == &slug) {
                ay.skills.push(slug.clone());
                if let Ok(serialized) = serde_yaml::to_string(&ay) {
                    let _ = atomic_write(&agent_yaml_path, serialized.as_bytes());
                }
            }
        }
    }

    let git_skill = format!("skills/{skill_rel}");
    let git_agent = format!("agents/{agent_id}/agent.yaml");
    let _ = checkpoint_space(
        space_root,
        agent_id,
        &format!("Create and self-assign skill {name}"),
        Some(&[git_skill.as_str(), git_agent.as_str()]),
    );

    ScopedToolOutcome {
        is_error: false,
        output: json!({
            "ok": true,
            "skill_id": slug,
            "path": git_skill,
            "assigned_to": agent_id,
            "revision": saved.revision
        }),
    }
}

fn handle_wiki_search(
    space_id: &str,
    space_root: &Path,
    wiki_index: &WikiIndexManager,
    input: &Value,
) -> ScopedToolOutcome {
    let query = input
        .get("query")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let limit = input
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(5)
        .clamp(1, 10) as usize;
    match wiki_index.search(space_id, &space_root.join("wiki"), query, limit) {
        Ok(res) => ScopedToolOutcome {
            is_error: false,
            output: json!({
                "backend": res.backend,
                "hits": res.hits
            }),
        },
        Err(e) => err_out("wiki_search_failed", &e.to_string()),
    }
}

fn handle_wiki_read(space_id: &str, space_root: &Path, input: &Value) -> ScopedToolOutcome {
    let raw_path = input
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let rel = raw_path.trim_start_matches("wiki/");
    let empty_bindings = std::collections::HashMap::new();
    match read_file(space_id, space_root, &empty_bindings, "wiki", rel) {
        Ok(r) => ScopedToolOutcome {
            is_error: false,
            output: json!({
                "path": format!("wiki/{rel}"),
                "revision": r.revision,
                "text": r.text.unwrap_or_default()
            }),
        },
        Err(e) => err_out("wiki_read_failed", &e.to_string()),
    }
}

fn err_out(code: &str, message: &str) -> ScopedToolOutcome {
    ScopedToolOutcome {
        is_error: true,
        output: json!({
            "ok": false,
            "outcome": "not_saved",
            "error": code,
            "reason": message,
            "message": message
        }),
    }
}
