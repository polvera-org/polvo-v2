use std::sync::Arc;

use serde_json::{Value, json};

use super::Runtime;
use super::tools::{ScopedToolOutcome, Tool, ToolCall, err_out, ok_out, string_field};
use crate::events::EventHub;
use crate::plans;
use crate::storage::Storage;
use crate::types::{DispatchPlanRequest, InlinePlanNode, RevisePlanRequest};

pub(super) fn submit_plan() -> Tool {
    Tool {
        name: "submit_plan",
        description: "Validate and dispatch a plan. Give one of source_path (a .plan file), source (the text of one) or nodes. Returns durable handles immediately. Main agent only. Does not wait for child answers.",
        main_agent_only: true,
        input_schema: json!({
            "type": "object",
            "properties": {
                "operation_id": { "type": "string" },
                "source_path": { "type": "string" },
                "source": { "type": "string" },
                "goal": { "type": "string" },
                "nodes": nodes_schema()
            }
        }),
        run: |call| dispatch(call, false),
    }
}

pub(super) fn delegate_task() -> Tool {
    Tool {
        name: "delegate_task",
        description: "Dispatch a one-node plan to a teammate. Returns a durable handle immediately. Main agent only.",
        main_agent_only: true,
        input_schema: json!({
            "type": "object",
            "properties": {
                "operation_id": { "type": "string" },
                "agent": { "type": "string" },
                "task": { "type": "string" },
                "artifact": { "type": "string" }
            },
            "required": ["agent", "task"]
        }),
        run: |call| dispatch(call, true),
    }
}

pub(super) fn revise_plan() -> Tool {
    Tool {
        name: "revise_plan",
        description: "Replace a live plan graph. Requires operation_id, graph_revision, reason, and the full desired nodes. Main agent only. Returns the snapshot immediately.",
        main_agent_only: true,
        input_schema: json!({
            "type": "object",
            "properties": {
                "plan_run_id": { "type": "string" },
                "operation_id": { "type": "string" },
                "graph_revision": { "type": "integer" },
                "reason": { "type": "string" },
                "nodes": nodes_schema(),
                "cancelled_nodes": { "type": "array", "items": { "type": "string" } }
            },
            "required": ["plan_run_id", "operation_id", "graph_revision", "reason", "nodes"]
        }),
        run: revise,
    }
}

fn nodes_schema() -> Value {
    json!({
        "type": "array",
        "items": {
            "type": "object",
            "properties": {
                "id": { "type": "string" },
                "phase": { "type": "string", "enum": ["plan", "build", "review", "document"] },
                "agent": { "type": "string", "description": "Agent id" },
                "title": { "type": "string" },
                "detail": { "type": "string" },
                "artifact": { "type": "string" },
                "depends_on": { "type": "array", "items": { "type": "string" } }
            },
            "required": ["id", "phase", "agent", "title"]
        }
    })
}

fn services<'a>(
    call: &ToolCall<'a>,
) -> Result<(&'a Storage, EventHub, Arc<dyn Runtime>), ScopedToolOutcome> {
    let extras = &call.extras;
    let storage = extras
        .storage
        .ok_or_else(|| err_out("storage_unavailable", "Plans require operational storage"))?;
    let hub = extras.hub.cloned().or_else(plans::installed_plan_hub);
    let runtime = extras
        .runtime
        .clone()
        .or_else(plans::installed_plan_runtime);
    match (hub, runtime) {
        (Some(hub), Some(runtime)) => Ok((storage, hub, runtime)),
        _ => Err(err_out("runtime_unavailable", "Plans require a runtime")),
    }
}

fn revise(call: &ToolCall<'_>) -> ScopedToolOutcome {
    let (storage, hub, runtime) = match services(call) {
        Ok(services) => services,
        Err(refused) => return refused,
    };
    let (plan_run_id, req) = match parse_revise_input(call.input) {
        Ok(parsed) => parsed,
        Err(message) => return err_out("invalid_revise", &message),
    };
    match plans::revise_plan(
        storage,
        &hub,
        runtime,
        call.space_id,
        call.space_root,
        call.agent_id,
        &plan_run_id,
        &req,
    ) {
        Ok(snapshot) => ok_out(json!({
            "ok": true,
            "outcome": "revised",
            "plan_run_id": snapshot.plan_run_id,
            "graph_revision": snapshot.graph_revision,
            "status": snapshot.status,
            "nodes": snapshot.nodes,
            "message": "Plan updated. Snapshot returned immediately."
        })),
        Err(e) => err_out("revise_failed", &e.to_string()),
    }
}

fn parse_revise_input(input: &Value) -> Result<(String, RevisePlanRequest), String> {
    let plan_run_id =
        string_field(input, "plan_run_id").ok_or_else(|| "plan_run_id is required".to_string())?;
    let operation_id = string_field(input, "operation_id")
        .ok_or_else(|| "operation_id is required".to_string())?;
    let graph_revision = input
        .get("graph_revision")
        .and_then(Value::as_u64)
        .ok_or_else(|| "graph_revision is required".to_string())? as u32;
    let reason = string_field(input, "reason").ok_or_else(|| "reason is required".to_string())?;
    let nodes = input
        .get("nodes")
        .ok_or_else(|| "nodes is required".to_string())
        .and_then(parse_nodes)?;
    let cancelled_nodes = match input.get("cancelled_nodes") {
        Some(value) => serde_json::from_value(value.clone())
            .map_err(|e| format!("invalid cancelled_nodes: {e}"))?,
        None => Vec::new(),
    };
    Ok((
        plan_run_id,
        RevisePlanRequest {
            operation_id,
            graph_revision,
            reason,
            nodes,
            cancelled_nodes,
        },
    ))
}

fn dispatch(call: &ToolCall<'_>, single: bool) -> ScopedToolOutcome {
    let (storage, hub, runtime) = match services(call) {
        Ok(services) => services,
        Err(refused) => return refused,
    };
    let req = match parse_dispatch_input(call, single) {
        Ok(req) => req,
        Err(message) => return err_out("invalid_plan", &message),
    };
    match plans::dispatch_plan(
        storage,
        &hub,
        runtime,
        call.space_id,
        call.space_root,
        call.agent_id,
        &req,
    ) {
        Ok(snapshot) => ok_out(json!({
            "ok": true,
            "outcome": "dispatched",
            "plan_run_id": snapshot.plan_run_id,
            "operation_id": snapshot.operation_id,
            "source_revision": snapshot.source_revision,
            "graph_revision": snapshot.graph_revision,
            "status": snapshot.status,
            "nodes": snapshot.nodes,
            "message": "Durable handles returned immediately. Child results arrive later as plan.child_finished events."
        })),
        Err(e) => err_out("dispatch_failed", &e.to_string()),
    }
}

fn parse_dispatch_input(call: &ToolCall<'_>, single: bool) -> Result<DispatchPlanRequest, String> {
    let input = call.input;
    let operation_id = string_field(input, "operation_id")
        .unwrap_or_else(|| format!("op_{}", uuid::Uuid::new_v4().simple()));
    let mut req = DispatchPlanRequest {
        operation_id,
        parent_thread_id: call.extras.thread_id.map(ToOwned::to_owned),
        parent_run_id: call.extras.run_id.map(ToOwned::to_owned),
        dispatcher_agent_id: None,
        source_path: string_field(input, "source_path").or_else(|| string_field(input, "path")),
        source: string_field(input, "source"),
        nodes: None,
        goal: string_field(input, "goal"),
        title: string_field(input, "title"),
    };
    if single {
        req.nodes = Some(vec![one_node(input)?]);
        req.source_path = None;
        req.source = None;
    } else if let Some(nodes) = input.get("nodes") {
        req.nodes = Some(parse_nodes(nodes)?);
    }
    if req.source_path.is_none() && req.source.is_none() && req.nodes.is_none() {
        return Err("submit_plan requires source_path, source, or nodes".to_string());
    }
    Ok(req)
}

fn one_node(input: &Value) -> Result<InlinePlanNode, String> {
    let agent = string_field(input, "agent").ok_or_else(|| "agent is required".to_string())?;
    let task = string_field(input, "task")
        .or_else(|| string_field(input, "title"))
        .ok_or_else(|| "task is required".to_string())?;
    Ok(InlinePlanNode {
        id: string_field(input, "id").unwrap_or_else(|| "delegate".to_string()),
        phase: string_field(input, "phase").unwrap_or_else(|| "build".to_string()),
        agent,
        title: task.clone(),
        depends_on: Vec::new(),
        detail: Some(task),
        artifact: string_field(input, "artifact"),
    })
}

fn parse_nodes(value: &Value) -> Result<Vec<InlinePlanNode>, String> {
    serde_json::from_value(value.clone()).map_err(|e| format!("invalid nodes: {e}"))
}
