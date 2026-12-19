use std::path::Path;

use serde_json::{Value, json};

use crate::plans::{dispatch_plan, revise_plan};
use crate::runtime::tools::{ScopedToolExtras, ScopedToolOutcome};
use crate::spaces::create_agent::caller_is_main_agent;
use crate::types::{DispatchPlanRequest, InlinePlanNode, RevisePlanRequest};

pub fn handle_submit_plan(
    space_id: &str,
    space_root: &Path,
    agent_id: &str,
    input: &Value,
    extras: ScopedToolExtras<'_>,
) -> ScopedToolOutcome {
    dispatch_from_tool(space_id, space_root, agent_id, input, extras, false)
}

pub fn handle_delegate_task(
    space_id: &str,
    space_root: &Path,
    agent_id: &str,
    input: &Value,
    extras: ScopedToolExtras<'_>,
) -> ScopedToolOutcome {
    dispatch_from_tool(space_id, space_root, agent_id, input, extras, true)
}

pub fn handle_revise_plan(
    space_id: &str,
    space_root: &Path,
    agent_id: &str,
    input: &Value,
    extras: ScopedToolExtras<'_>,
) -> ScopedToolOutcome {
    if !caller_is_main_agent(space_root, space_id, agent_id) {
        return err_out(
            "main_agent_required",
            "Only the current main agent can revise a plan",
        );
    }
    let Some(storage) = extras.storage else {
        return err_out(
            "storage_unavailable",
            "Plan revision requires operational storage",
        );
    };
    let owned_hub = extras
        .hub
        .cloned()
        .or_else(crate::plans::installed_plan_hub);
    let Some(hub) = owned_hub.as_ref() else {
        return err_out(
            "runtime_unavailable",
            "Plan revision requires the event hub",
        );
    };
    let Some(runtime) = extras
        .runtime
        .clone()
        .or_else(crate::plans::installed_plan_runtime)
    else {
        return err_out("runtime_unavailable", "Plan revision requires a runtime");
    };
    let (plan_run_id, req) = match parse_revise_input(input) {
        Ok(parsed) => parsed,
        Err(message) => return err_out("invalid_revise", &message),
    };
    match revise_plan(
        storage,
        hub,
        runtime,
        space_id,
        space_root,
        agent_id,
        &plan_run_id,
        &req,
    ) {
        Ok(snapshot) => ScopedToolOutcome {
            is_error: false,
            output: json!({
                "ok": true,
                "outcome": "revised",
                "plan_run_id": snapshot.plan_run_id,
                "graph_revision": snapshot.graph_revision,
                "status": snapshot.status,
                "nodes": snapshot.nodes,
                "message": "Plan updated. Snapshot returned immediately."
            }),
        },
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

fn dispatch_from_tool(
    space_id: &str,
    space_root: &Path,
    agent_id: &str,
    input: &Value,
    extras: ScopedToolExtras<'_>,
    single: bool,
) -> ScopedToolOutcome {
    if !caller_is_main_agent(space_root, space_id, agent_id) {
        return err_out(
            "main_agent_required",
            "Only the current main agent can dispatch a plan",
        );
    }
    let Some(storage) = extras.storage else {
        return err_out(
            "storage_unavailable",
            "Plan dispatch requires operational storage",
        );
    };
    let owned_hub = extras
        .hub
        .cloned()
        .or_else(crate::plans::installed_plan_hub);
    let Some(hub) = owned_hub.as_ref() else {
        return err_out(
            "runtime_unavailable",
            "Plan dispatch requires the event hub",
        );
    };
    let Some(runtime) = extras
        .runtime
        .clone()
        .or_else(crate::plans::installed_plan_runtime)
    else {
        return err_out("runtime_unavailable", "Plan dispatch requires a runtime");
    };
    let req = match parse_dispatch_input(input, extras, single) {
        Ok(req) => req,
        Err(message) => return err_out("invalid_plan", &message),
    };
    match dispatch_plan(storage, hub, runtime, space_id, space_root, agent_id, &req) {
        Ok(snapshot) => ScopedToolOutcome {
            is_error: false,
            output: json!({
                "ok": true,
                "outcome": "dispatched",
                "plan_run_id": snapshot.plan_run_id,
                "operation_id": snapshot.operation_id,
                "source_revision": snapshot.source_revision,
                "status": snapshot.status,
                "nodes": snapshot.nodes,
                "message": "Durable handles returned immediately. Child results arrive later as plan.child_finished events."
            }),
        },
        Err(e) => err_out("dispatch_failed", &e.to_string()),
    }
}

fn parse_dispatch_input(
    input: &Value,
    extras: ScopedToolExtras<'_>,
    single: bool,
) -> Result<DispatchPlanRequest, String> {
    let operation_id = input
        .get("operation_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("op_{}", uuid::Uuid::new_v4().simple()));
    let mut req = DispatchPlanRequest {
        operation_id,
        parent_thread_id: extras.thread_id.map(ToOwned::to_owned),
        parent_run_id: extras.run_id.map(ToOwned::to_owned),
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

fn string_field(input: &Value, key: &str) -> Option<String> {
    input
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn err_out(code: &str, message: &str) -> ScopedToolOutcome {
    ScopedToolOutcome {
        is_error: true,
        output: json!({
            "ok": false,
            "error": code,
            "reason": message,
            "message": message
        }),
    }
}
