use std::path::Path;

use serde_json::{Value, json};

use crate::runtime::team_tools::{Delegate, StartWorkflow};
use crate::runtime::{TurnRequest, team_tools};
use crate::spaces::create_agent::caller_is_main_agent;
use crate::storage::Storage;
use crate::types::{AgentId, RunId, SpaceId, ThreadId};
use crate::wiki::WikiIndexManager;

#[derive(Debug, Clone)]
pub struct ScopedToolOutcome {
    pub is_error: bool,
    pub output: Value,
}

#[derive(Clone, Default)]
pub struct ScopedToolExtras<'a> {
    pub storage: Option<&'a Storage>,
    pub thread_id: Option<&'a ThreadId>,
    pub run_id: Option<&'a RunId>,
    pub delegate: Option<&'a Delegate>,
    pub start_workflow: Option<&'a StartWorkflow>,
}

pub(super) struct ToolCall<'a> {
    pub space_id: &'a SpaceId,
    pub space_root: &'a Path,
    pub agent_id: &'a AgentId,
    pub wiki_index: &'a WikiIndexManager,
    pub input: &'a Value,
    pub extras: ScopedToolExtras<'a>,
}

pub(super) struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    pub main_agent_only: bool,
    pub input_schema: Value,
    pub run: fn(&ToolCall<'_>) -> ScopedToolOutcome,
}

/// Every Polvo tool. What an agent changes about itself is a file in `/workspace/self`, not a tool.
fn tools() -> Vec<Tool> {
    vec![
        wiki_search(),
        team_tools::create_agent(),
        team_tools::delegate_task(),
        team_tools::run_workflow(),
    ]
}

/// Whether a chat holds a message from outside Polvo. Its agent has none of the main agent's
/// tools: it creates no agent, gives no task and starts no workflow. A chat that cannot be read
/// counts as one.
fn is_outside_chat(
    storage: Option<&Storage>,
    space_id: &SpaceId,
    thread_id: Option<&ThreadId>,
) -> bool {
    let (Some(storage), Some(thread_id)) = (storage, thread_id) else {
        return false;
    };
    storage.is_outside_chat(space_id, thread_id).unwrap_or(true)
}

/// The tools the agent of a turn is told about, in the form that models and the MCP proxy expect.
pub fn tool_definitions(storage: &Storage, turn: &TurnRequest, is_main_agent: bool) -> Vec<Value> {
    let main_agent_tools =
        is_main_agent && !is_outside_chat(Some(storage), &turn.space_id, Some(&turn.thread_id));
    tools()
        .into_iter()
        .filter(|tool| main_agent_tools || !tool.main_agent_only)
        .map(|tool| {
            json!({
                "name": tool.name,
                "description": tool.description,
                "input_schema": tool.input_schema
            })
        })
        .collect()
}

pub fn execute_scoped_tool_with(
    space_id: &SpaceId,
    space_root: &Path,
    agent_id: &AgentId,
    wiki_index: &WikiIndexManager,
    tool_name: &str,
    input: &Value,
    extras: ScopedToolExtras<'_>,
) -> ScopedToolOutcome {
    let Some(tool) = tools().into_iter().find(|tool| tool.name == tool_name) else {
        return err_out(
            "unknown_tool",
            &format!("Unknown Polvo caller tool '{tool_name}'"),
        );
    };
    if tool.main_agent_only && !caller_is_main_agent(space_root, space_id, agent_id) {
        return err_out(
            "main_agent_required",
            &format!("Only the main agent can call {tool_name}"),
        );
    }
    if tool.main_agent_only && is_outside_chat(extras.storage, space_id, extras.thread_id) {
        return err_out(
            "outside_chat",
            &format!("A chat with a message from outside cannot call {tool_name}"),
        );
    }
    (tool.run)(&ToolCall {
        space_id,
        space_root,
        agent_id,
        wiki_index,
        input,
        extras,
    })
}

/// Runs a tool for the agent of a turn.
pub(super) fn execute_turn_tool(
    turn: &TurnRequest,
    space_root: &Path,
    storage: &Storage,
    wiki_index: &WikiIndexManager,
    name: &str,
    input: &Value,
) -> ScopedToolOutcome {
    let extras = ScopedToolExtras {
        storage: Some(storage),
        thread_id: Some(&turn.thread_id),
        run_id: Some(&turn.run_id),
        delegate: turn.delegate.as_ref(),
        start_workflow: turn.start_workflow.as_ref(),
    };
    execute_scoped_tool_with(
        &turn.space_id,
        space_root,
        &turn.agent_id,
        wiki_index,
        name,
        input,
        extras,
    )
}

fn wiki_search() -> Tool {
    Tool {
        name: "wiki_search",
        description: "Search the space's shared Markdown wiki. `backend` says which search ran: `qmd` finds notes by meaning, `sqlite_fts` by their words; `status` says why qmd did not answer.",
        main_agent_only: false,
        input_schema: json!({
            "type": "object",
            "properties": {
                "query": { "type": "string" },
                "limit": { "type": "integer", "minimum": 1, "maximum": 10 }
            },
            "required": ["query"]
        }),
        run: |call| {
            let query = string_field(call.input, "query").unwrap_or_default();
            let limit = call.input["limit"].as_u64().unwrap_or(5).clamp(1, 10) as usize;
            let wiki_dir = call.space_root.join("wiki");
            match call
                .wiki_index
                .search(call.space_id, &wiki_dir, &query, limit)
            {
                Ok(res) => ok_out(
                    json!({ "backend": res.backend, "status": res.status, "hits": res.hits }),
                ),
                Err(e) => err_out("wiki_search_failed", &e.to_string()),
            }
        },
    }
}

pub(super) fn string_field(input: &Value, key: &str) -> Option<String> {
    input
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

pub(super) fn ok_out(output: Value) -> ScopedToolOutcome {
    ScopedToolOutcome {
        is_error: false,
        output,
    }
}

pub(super) fn err_out(code: &str, message: &str) -> ScopedToolOutcome {
    ScopedToolOutcome {
        is_error: true,
        output: json!({ "ok": false, "error": code, "message": message }),
    }
}
