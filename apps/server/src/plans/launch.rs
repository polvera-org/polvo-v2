use anyhow::Result;
use serde_json::json;

use crate::plans::prompt::compose_child_prompt;
use crate::storage::{EnqueueSendResult, NewMessage, payload_hash};
use crate::turns::Turns;
use crate::types::{
    ClaimedPlanNode, MAX_CONCURRENT_PLAN_WORKERS, MessageRole, NodeState, PlanRunSnapshot,
    PlanState, SpaceId, ThreadId,
};

/// One space-wide scheduling path: claim fairly, then start claimed attempts.
pub fn schedule_ready_work(turns: &Turns, space_id: &SpaceId) -> Result<()> {
    loop {
        let claimed = turns
            .storage
            .claim_ready_nodes(space_id, MAX_CONCURRENT_PLAN_WORKERS)?;
        if claimed.is_empty() {
            break;
        }
        // All are queued before the first one starts, so that each agent sees the others at work.
        let mut queued = Vec::new();
        let result = claimed.iter().try_for_each(|node| {
            let snapshot = turns
                .storage
                .get_plan_run(space_id, &node.plan_run_id)?
                .ok_or_else(|| anyhow::anyhow!("plan run missing after claim"))?;
            if snapshot.status == PlanState::Cancelled {
                return Ok(());
            }
            queued.extend(queue_claimed_node(turns, space_id, &snapshot, node)?);
            anyhow::Ok(())
        });
        for (thread_id, prompt, turn) in queued {
            turns.start(space_id, &thread_id, prompt, turn);
        }
        result?;
    }
    Ok(())
}

fn queue_claimed_node(
    turns: &Turns,
    space_id: &SpaceId,
    snapshot: &PlanRunSnapshot,
    node: &ClaimedPlanNode,
) -> Result<Option<(ThreadId, String, EnqueueSendResult)>> {
    let Some(current) = snapshot.nodes.iter().find(|n| n.node_id == node.node_id) else {
        return Ok(None);
    };
    if current.state != NodeState::Running || current.attempt_id.as_ref() != Some(&node.attempt_id)
    {
        return Ok(None);
    }
    let title = format!("{} · {}", node.node_id, node.title);
    let thread = turns
        .storage
        .create_thread(space_id, &node.agent_id, &title)?;
    let prompt = compose_child_prompt(&turns.storage, node, snapshot.goal.as_deref());
    let request_id = format!("plan:{}", node.attempt_id).into();
    let hash = payload_hash(&json!({
        "plan_run_id": snapshot.plan_run_id,
        "attempt_id": node.attempt_id,
        "text": prompt
    }));
    // The task comes from the chat that gave it, not from the owner.
    let enqueued = turns
        .storage
        .enqueue(
            space_id,
            &format!("plan:{}", snapshot.plan_run_id),
            &request_id,
            &thread.id,
            NewMessage {
                role: MessageRole::Teammate,
                from_thread_id: snapshot.parent_thread_id.as_ref(),
                step_outcome: None,
                delegated_by: None,
                text: &prompt,
            },
            &hash,
        )
        .map_err(|e| anyhow::anyhow!("failed to enqueue child turn: {e:?}"))?;
    turns
        .storage
        .bind_attempt_launch(&node.attempt_id, &thread.id, &enqueued.ack.run_id)?;
    Ok(Some((thread.id, prompt, enqueued)))
}
