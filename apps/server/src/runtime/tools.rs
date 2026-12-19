use std::collections::HashMap;
use std::path::Path;

use serde_json::{Value, json};

use crate::spaces::fs::{SpaceFsError, create_file, read_file, save_file};
use crate::spaces::git::checkpoint_space;
use crate::spaces::schema::{AgentYaml, atomic_write, slugify_id};
use crate::wiki::WikiIndexManager;

/// Result of executing a scoped Polvo caller tool (`ToolCallWaiting` -> `submit_tool_result`).
#[derive(Debug, Clone)]
pub struct ScopedToolOutcome {
    pub is_error: bool,
    pub output: Value,
}

/// Execute a validated Polvo caller tool inside the agent's space boundary:
/// - `write_memory`: direct RW to `agents/<agent_id>/MEMORY.md` or `agents/<agent_id>/memory/<note>.md`
/// - `create_skill`: creates `skills/<slug>/SKILL.md`, rejects overwrites/traversal, self-assigns ONLY to calling agent
/// - `wiki_search`: bounded full-text retrieval over the space's shared wiki
/// - `wiki_read`: read a specific note under `wiki/`
/// - `edit_identity` / any non-memory identity edit: explicitly refused until Phase 5 proposals ship (never fakes success)
pub fn execute_scoped_tool(
    space_id: &str,
    space_root: &Path,
    agent_id: &str,
    wiki_index: &WikiIndexManager,
    tool_name: &str,
    input: &Value,
) -> ScopedToolOutcome {
    match tool_name {
        "write_memory" => handle_write_memory(space_id, space_root, agent_id, input),
        "create_skill" => handle_create_skill(space_id, space_root, agent_id, input),
        "wiki_search" => handle_wiki_search(space_id, space_root, wiki_index, input),
        "wiki_read" => handle_wiki_read(space_id, space_root, input),
        "edit_soul" | "edit_agent_config" | "edit_identity" => ScopedToolOutcome {
            is_error: true,
            output: json!({
                "error": "proposals_not_enabled",
                "message": "Core identity and agent.yaml edits require a proposal card (Phase 5) and cannot be applied directly. Use write_memory for personal memory updates."
            }),
        },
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
            return ScopedToolOutcome {
                is_error: true,
                output: json!({ "error": "missing_content", "message": "content is required" }),
            };
        }
    };

    // Confine strictly to this agent's MEMORY.md or memory/*.md
    let rel_under_agents = if note == "MEMORY.md" || note.is_empty() {
        format!("{agent_id}/MEMORY.md")
    } else if let Some(sub) = note.strip_prefix("memory/") {
        if sub.is_empty() || sub.contains("..") || sub.contains('/') || !sub.ends_with(".md") {
            return ScopedToolOutcome {
                is_error: true,
                output: json!({
                    "error": "invalid_memory_path",
                    "message": "Memory notes must be MEMORY.md or memory/<name>.md"
                }),
            };
        }
        format!("{agent_id}/memory/{sub}")
    } else {
        return ScopedToolOutcome {
            is_error: true,
            output: json!({
                "error": "invalid_memory_path",
                "message": "Only MEMORY.md or memory/<name>.md may be written directly; core identity changes require proposals."
            }),
        };
    };

    let expected_rev = input.get("expected_revision").and_then(Value::as_str);
    let empty_bindings = HashMap::new();
    match save_file(
        space_id,
        space_root,
        &empty_bindings,
        "agents",
        &rel_under_agents,
        content,
        expected_rev,
    ) {
        Ok(saved) => {
            let git_rel = format!("agents/{rel_under_agents}");
            let _ = checkpoint_space(
                space_root,
                agent_id,
                &format!("Update memory {note}"),
                Some(&[git_rel.as_str()]),
            );
            ScopedToolOutcome {
                is_error: false,
                output: json!({
                    "ok": true,
                    "path": git_rel,
                    "revision": saved.revision,
                    "size_bytes": saved.size_bytes
                }),
            }
        }
        Err(SpaceFsError::RevisionConflict { current_revision, .. }) => ScopedToolOutcome {
            is_error: true,
            output: json!({
                "error": "revision_conflict",
                "current_revision": current_revision,
                "message": "Memory file changed concurrently; read latest revision and retry."
            }),
        },
        Err(e) => ScopedToolOutcome {
            is_error: true,
            output: json!({ "error": "write_failed", "message": e.to_string() }),
        },
    }
}

fn handle_create_skill(
    space_id: &str,
    space_root: &Path,
    agent_id: &str,
    input: &Value,
) -> ScopedToolOutcome {
    let name = input.get("name").and_then(Value::as_str).unwrap_or("").trim();
    let description = input
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let body = input.get("body").and_then(Value::as_str).unwrap_or("").trim();

    if name.is_empty() || body.is_empty() {
        return ScopedToolOutcome {
            is_error: true,
            output: json!({
                "error": "invalid_skill",
                "message": "Both 'name' and 'body' are required to create a skill"
            }),
        };
    }

    let slug = slugify_id(name);
    let skill_rel = format!("{slug}/SKILL.md");
    let skill_markdown = format!(
        "---\nname: {name}\ndescription: {}\n---\n\n{body}\n",
        if description.is_empty() { name } else { description }
    );

    let empty_bindings = HashMap::new();
    // create_file strictly rejects overwriting an existing skill!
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
            return ScopedToolOutcome {
                is_error: true,
                output: json!({
                    "error": "skill_exists",
                    "message": format!("Skill '{slug}' already exists; overwriting existing skills is not permitted.")
                }),
            };
        }
        Err(e) => {
            return ScopedToolOutcome {
                is_error: true,
                output: json!({ "error": "create_skill_failed", "message": e.to_string() }),
            };
        }
    };

    // Self-assign ONLY to the calling agent (never shares with siblings)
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
    let query = input.get("query").and_then(Value::as_str).unwrap_or("").trim();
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
        Err(e) => ScopedToolOutcome {
            is_error: true,
            output: json!({ "error": "wiki_search_failed", "message": e.to_string() }),
        },
    }
}

fn handle_wiki_read(space_id: &str, space_root: &Path, input: &Value) -> ScopedToolOutcome {
    let raw_path = input.get("path").and_then(Value::as_str).unwrap_or("").trim();
    let rel = raw_path.trim_start_matches("wiki/");
    let empty_bindings = HashMap::new();
    match read_file(space_id, space_root, &empty_bindings, "wiki", rel) {
        Ok(r) => ScopedToolOutcome {
            is_error: false,
            output: json!({
                "path": format!("wiki/{rel}"),
                "revision": r.revision,
                "text": r.text.unwrap_or_default()
            }),
        },
        Err(e) => ScopedToolOutcome {
            is_error: true,
            output: json!({ "error": "wiki_read_failed", "message": e.to_string() }),
        },
    }
}
