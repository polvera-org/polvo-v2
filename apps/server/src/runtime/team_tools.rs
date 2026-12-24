use std::sync::Arc;

use serde_json::{Value, json};

use super::tools::{ScopedToolOutcome, Tool, ToolCall, err_out, ok_out, string_field};
use crate::spaces::create_agent::create_specialist_agent;
use crate::types::{AgentId, CreateAgentRequest, RunId, SpaceId, Started, ThreadId};

/// Starts a teammate's turn for an agent that asks for one. Each turn brings its own.
pub type Delegate = Arc<dyn Fn(DelegatedTask<'_>) -> anyhow::Result<Started> + Send + Sync>;

/// A task that an agent gives to a teammate during its turn.
pub struct DelegatedTask<'a> {
    pub space_id: &'a SpaceId,
    /// The agent that asks, in this chat and this turn.
    pub caller: &'a AgentId,
    pub thread_id: &'a ThreadId,
    pub run_id: &'a RunId,
    pub agent: &'a AgentId,
    pub task: &'a str,
    pub artifact: Option<&'a str>,
}

/// Starts a workflow for an agent that asks for one. Each turn brings its own.
pub type StartWorkflow =
    Arc<dyn Fn(WorkflowCall<'_>) -> anyhow::Result<sandcrab_workflow::RunId> + Send + Sync>;

/// A saved workflow that an agent starts during its turn.
pub struct WorkflowCall<'a> {
    pub space_id: &'a SpaceId,
    /// The agent that asks, in this chat.
    pub caller: &'a AgentId,
    pub thread_id: &'a ThreadId,
    /// `workflows/<name>.yaml` in the space.
    pub name: &'a str,
    pub input: &'a Value,
}

pub(super) fn delegate_task() -> Tool {
    Tool {
        name: "delegate_task",
        description: "Start a teammate's turn in its own chat. The task's first line is the chat's title; the teammate gets the whole task. Returns at once; the result arrives later in this chat. Main agent only.",
        main_agent_only: true,
        in_outside_chats: false,
        input_schema: json!({
            "type": "object",
            "properties": {
                "agent": { "type": "string", "description": "Agent id" },
                "task": { "type": "string" },
                "artifact": { "type": "string", "description": "What the teammate should hand back" }
            },
            "required": ["agent", "task"]
        }),
        run: |call| {
            let (Some(agent), Some(task)) = (
                string_field(call.input, "agent"),
                string_field(call.input, "task"),
            ) else {
                return err_out("invalid_delegation", "agent and task are required");
            };
            let extras = &call.extras;
            let (Some(delegate), Some(thread_id), Some(run_id)) =
                (extras.delegate, extras.thread_id, extras.run_id)
            else {
                return err_out("runtime_unavailable", "Delegation needs a turn of a chat");
            };
            delegate_in_turn(
                delegate,
                DelegatedTask {
                    space_id: call.space_id,
                    caller: call.agent_id,
                    thread_id,
                    run_id,
                    agent: &agent.into(),
                    task: &task,
                    artifact: string_field(call.input, "artifact").as_deref(),
                },
            )
        },
    }
}

/// Gives the task and says where it went, or why it was refused.
pub(super) fn delegate_in_turn(delegate: &Delegate, task: DelegatedTask<'_>) -> ScopedToolOutcome {
    let agent = task.agent.clone();
    match delegate(task) {
        Ok(started) => ok_out(json!({
            "ok": true,
            "thread_id": started.thread_id,
            "run_id": started.run_id,
            "agent": agent
        })),
        Err(refused) => err_out("delegation_refused", &refused.to_string()),
    }
}

pub(super) fn run_workflow() -> Tool {
    Tool {
        name: "run_workflow",
        description: "Start a workflow: several steps for teammates, each started when the steps it depends on are done. It runs the saved file workflows/<name>.yaml: write the file first, and show it to the owner before you run it. Returns at once; one message arrives in this chat when the run has ended. Main agent only.",
        main_agent_only: true,
        in_outside_chats: false,
        input_schema: json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "The saved workflow: the file workflows/<name>.yaml" },
                "input": { "description": "What this run is about. Every agent_turn step reads it under its task. An action step never gets it: its input is the `input` of the step. At most 64 KiB." }
            },
            "required": ["name"]
        }),
        run: |call| {
            let Some(name) = string_field(call.input, "name") else {
                return err_out("invalid_workflow", "name is required");
            };
            let extras = &call.extras;
            let (Some(start), Some(thread_id)) = (extras.start_workflow, extras.thread_id) else {
                return err_out("runtime_unavailable", "A workflow needs a turn of a chat");
            };
            start_workflow_in_turn(
                start,
                WorkflowCall {
                    space_id: call.space_id,
                    caller: call.agent_id,
                    thread_id,
                    name: &name,
                    input: call.input.get("input").unwrap_or(&Value::Null),
                },
            )
        },
    }
}

/// Starts the workflow and says which run it is, or why it was refused.
pub(super) fn start_workflow_in_turn(
    start: &StartWorkflow,
    call: WorkflowCall<'_>,
) -> ScopedToolOutcome {
    match start(call) {
        Ok(run_id) => ok_out(json!({ "ok": true, "run_id": run_id })),
        Err(refused) => err_out("workflow_refused", &format!("{refused:#}")),
    }
}

pub(super) fn create_agent() -> Tool {
    Tool {
        name: "create_agent",
        description: "Create a specialist with a stable id, or return the existing agent unchanged. Main agent only. Does not overwrite SOUL/yaml or edit Polvo core settings.",
        main_agent_only: true,
        in_outside_chats: false,
        input_schema: json!({
            "type": "object",
            "properties": {
                "id": { "type": "string", "description": "Stable agent id; derived from name when omitted" },
                "name": { "type": "string" },
                "purpose": { "type": "string" },
                "role": { "type": "string" },
                "personality": { "type": "string" },
                "soul": { "type": "string" },
                "character_seed": { "type": "string" },
                "shape": { "type": "string" },
                "color": { "type": "string" },
                "model": { "type": "string" },
                "skills": { "type": "array", "items": { "type": "string" } },
                "projects": { "type": "array", "items": { "type": "string" } }
            },
            "required": ["name"]
        }),
        run: run_create_agent,
    }
}

fn run_create_agent(call: &ToolCall<'_>) -> ScopedToolOutcome {
    let Some(name) = string_field(call.input, "name") else {
        return err_out(
            "invalid_create_agent",
            "name is required to create an agent",
        );
    };
    let field = |key| string_field(call.input, key);
    let req = CreateAgentRequest {
        id: field("id").map(AgentId::from),
        name,
        role: field("role"),
        purpose: field("purpose"),
        color: field("color"),
        shape: field("shape"),
        character_seed: field("character_seed"),
        model: field("model"),
        soul: field("soul"),
        personality: field("personality"),
        skills: string_list_field(call.input, "skills"),
        projects: string_list_field(call.input, "projects"),
    };
    match create_specialist_agent(
        call.space_root,
        call.space_id,
        call.agent_id,
        &req,
        call.extras.storage,
    ) {
        Ok(outcome) => ok_out(json!({
            "ok": true,
            "outcome": if outcome.created { "created" } else { "existing" },
            "created": outcome.created,
            "delegated_from": outcome.delegated_from,
            "checkpoint": outcome.checkpoint,
            "agent": outcome.agent
        })),
        Err(e) => err_out("create_agent_failed", &e.to_string()),
    }
}

fn string_list_field(input: &Value, key: &str) -> Option<Vec<String>> {
    let arr = input.get(key)?.as_array()?;
    Some(
        arr.iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .collect(),
    )
}
