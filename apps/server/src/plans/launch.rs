use std::sync::Arc;

use anyhow::Result;
use serde_json::json;

use crate::events::EventHub;
use crate::plans::prompt::compose_child_prompt;
use crate::runtime::{Runtime, TurnRequest};
use crate::spaces::spawn_runtime_turn;
use crate::storage::{Storage, payload_hash};
use crate::types::{ClaimedPlanNode, EventEnvelope, MAX_CONCURRENT_PLAN_WORKERS, PlanRunSnapshot};

/// One space-wide scheduling path: claim fairly, then start claimed attempts.
pub fn schedule_ready_work(
    storage: &Storage,
    hub: &EventHub,
    runtime: Arc<dyn Runtime>,
    space_id: &str,
) -> Result<()> {
    loop {
        let claimed = storage
            .store()
            .claim_ready_nodes(space_id, MAX_CONCURRENT_PLAN_WORKERS)?;
        if claimed.is_empty() {
            break;
        }
        for node in claimed {
            let snapshot = storage
                .store()
                .get_plan_run(space_id, &node.plan_run_id)?
                .ok_or_else(|| anyhow::anyhow!("plan run missing after claim"))?;
            if snapshot.status == "cancelled" {
                continue;
            }
            start_claimed_node(storage, hub, runtime.clone(), space_id, &snapshot, &node)?;
        }
    }
    Ok(())
}

pub fn launch_ready_nodes(
    storage: &Storage,
    hub: &EventHub,
    runtime: Arc<dyn Runtime>,
    space_id: &str,
    plan_run_id: &str,
) -> Result<PlanRunSnapshot> {
    schedule_ready_work(storage, hub, runtime, space_id)?;
    storage
        .store()
        .get_plan_run(space_id, plan_run_id)?
        .ok_or_else(|| anyhow::anyhow!("plan run missing after launch"))
}

fn start_claimed_node(
    storage: &Storage,
    hub: &EventHub,
    runtime: Arc<dyn Runtime>,
    space_id: &str,
    snapshot: &PlanRunSnapshot,
    node: &ClaimedPlanNode,
) -> Result<()> {
    let Some(current) = snapshot.nodes.iter().find(|n| n.node_id == node.node_id) else {
        return Ok(());
    };
    if current.state != "running" || current.attempt_id.as_deref() != Some(&node.attempt_id) {
        return Ok(());
    }
    let title = format!("{} · {}", node.node_id, node.title);
    let thread = storage.create_thread(space_id, &node.agent_id, &title)?;
    let prompt = compose_child_prompt(storage.store(), node, snapshot.goal.as_deref());
    let request_id = format!("plan:{}", node.attempt_id);
    let hash = payload_hash(&json!({
        "plan_run_id": snapshot.plan_run_id,
        "attempt_id": node.attempt_id,
        "text": prompt
    }));
    let enqueued = storage
        .enqueue_send(
            space_id,
            &format!("plan:{}", snapshot.plan_run_id),
            &request_id,
            &thread.id,
            &prompt,
            &hash,
        )
        .map_err(|e| anyhow::anyhow!("failed to enqueue child turn: {e:?}"))?;
    storage
        .store()
        .bind_attempt_launch(&node.attempt_id, &thread.id, &enqueued.ack.run_id)?;
    if !enqueued.replayed {
        publish_later(hub.clone(), enqueued.events);
        let prepared = crate::git::prepare_turn_checkout(
            storage,
            space_id,
            "plan",
            &enqueued.ack.run_id,
            &enqueued.ack.run_id,
            &enqueued.project_dir,
            &thread.id,
            &node.agent_id,
            &prompt,
            enqueued.native_session_id.as_deref(),
            &enqueued.readonly_dir,
        )?;
        if !prepared.deferred {
            spawn_runtime_turn(
                storage.clone(),
                hub.clone(),
                runtime,
                TurnRequest {
                    space_id: space_id.to_string(),
                    agent_id: node.agent_id.clone(),
                    thread_id: thread.id,
                    run_id: enqueued.ack.run_id,
                    text: prompt,
                    native_session_id: enqueued.native_session_id,
                    project_dir: prepared.project_dir,
                    readonly_dir: enqueued.readonly_dir,
                    ..Default::default()
                },
            );
        }
    }
    Ok(())
}

fn publish_later(hub: EventHub, events: Vec<EventEnvelope>) {
    if events.is_empty() {
        return;
    }
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            hub.publish_many(&events).await;
        });
    }
}
