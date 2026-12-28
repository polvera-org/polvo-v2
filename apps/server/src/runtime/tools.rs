use std::path::Path;
use std::sync::atomic::AtomicBool;

use serde_json::{Value, json};
use tokio::sync::watch;

use crate::arms::ConnectedArms;
use crate::runtime::team_tools::{Delegate, StartWorkflow};
use crate::runtime::{TurnRequest, action_tool, team_tools, workbench_tools};
use crate::spaces::create_agent::caller_is_main_agent;
use crate::storage::{SecretStore, Storage};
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
    pub secrets: Option<&'a SecretStore>,
    /// Polvo's data folder, where the extensions are.
    pub data_dir: Option<&'a Path>,
    pub arms: Option<&'a ConnectedArms>,
    /// Turns true when the turn is cancelled, and closes when the turn is over. A tool that
    /// waits stops then.
    pub stopped: Option<&'a watch::Receiver<bool>>,
    /// Set when the program of an action starts, so that its turn is not tried again.
    pub ran_an_action: Option<&'a AtomicBool>,
}

/// What the tools use of the server, the same for every turn.
#[derive(Clone, Copy)]
pub struct ToolServices<'a> {
    pub storage: &'a Storage,
    pub wiki_index: &'a WikiIndexManager,
    pub secrets: &'a SecretStore,
    pub data_dir: &'a Path,
    pub arms: &'a ConnectedArms,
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
    /// Whether the agent still has it in a chat with a message from outside Polvo.
    pub in_outside_chats: bool,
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
        action_tool::run_action(),
        workbench_tools::open_workbench(),
        workbench_tools::remove_workbench(),
    ]
}

/// Whether a chat holds a message from outside Polvo. Its agent has only the tools marked
/// `in_outside_chats`: it creates no agent, gives no task, starts no workflow, runs no action and
/// opens no workbench. Its block says nothing of the owner's computers, of proposals and decisions
/// on them, or of unsaved files, and names nothing that is missing. A chat that cannot be read
/// counts as one.
pub(super) fn is_outside_chat(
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
    let outside = is_outside_chat(Some(storage), &turn.space_id, Some(&turn.thread_id));
    tools()
        .into_iter()
        .filter(|tool| is_main_agent || !tool.main_agent_only)
        .filter(|tool| !outside || tool.in_outside_chats)
        .map(|tool| {
            json!({
                "name": tool.name,
                "description": tool.description,
                "input_schema": tool.input_schema
            })
        })
        .collect()
}

/// Every call of a tool comes through here, on a thread that may block. Who may not call a
/// tool is refused here, so that one rule covers them all.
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
    if !tool.in_outside_chats && is_outside_chat(extras.storage, space_id, extras.thread_id) {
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

/// Runs a tool for the agent of a turn. `stopped` is the signal of the turn's run.
pub(super) fn execute_turn_tool(
    turn: &TurnRequest,
    space_root: &Path,
    services: ToolServices<'_>,
    stopped: &watch::Receiver<bool>,
    name: &str,
    input: &Value,
) -> ScopedToolOutcome {
    let extras = ScopedToolExtras {
        storage: Some(services.storage),
        thread_id: Some(&turn.thread_id),
        run_id: Some(&turn.run_id),
        delegate: turn.delegate.as_ref(),
        start_workflow: turn.start_workflow.as_ref(),
        secrets: Some(services.secrets),
        data_dir: Some(services.data_dir),
        arms: Some(services.arms),
        stopped: Some(stopped),
        ran_an_action: Some(&turn.ran_an_action),
    };
    execute_scoped_tool_with(
        &turn.space_id,
        space_root,
        &turn.agent_id,
        services.wiki_index,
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
        in_outside_chats: true,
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
