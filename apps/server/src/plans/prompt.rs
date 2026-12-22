use crate::storage::Storage;
use crate::types::{AttemptState, ClaimedPlanNode, NodeId, PlanState};

pub fn compose_child_prompt(
    storage: &Storage,
    node: &ClaimedPlanNode,
    goal: Option<&str>,
) -> String {
    let mut out = String::new();
    // The overview and the other agents see the start of this message.
    out.push_str(&format!("Task `{}`: {}\n", node.node_id, node.title));
    if let Some(detail) = node
        .detail
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        out.push_str("\nInstructions:\n");
        out.push_str(detail);
        out.push('\n');
    }
    if let Some(goal) = goal.map(str::trim).filter(|s| !s.is_empty()) {
        out.push_str("\nPlan goal:\n");
        out.push_str(goal);
        out.push('\n');
    }
    if let Ok(preds) = storage.predecessor_summaries(&node.plan_run_id, &node.depends_on)
        && !preds.is_empty()
    {
        out.push_str("\nDependency summaries:\n");
        for pred in preds {
            // Short, so the prompts of a big plan stay small. The whole result is in the step's chat.
            let summary = if pred.summary.trim().is_empty() {
                "completed".to_string()
            } else {
                compact_result_summary(&pred.summary)
            };
            out.push_str(&format!("- {} ({}): {summary}\n", pred.node_id, pred.title));
        }
    }
    if let Some(artifact) = node
        .artifact
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        out.push_str("\nExpected artifact:\n");
        out.push_str(artifact);
        out.push('\n');
    }
    out.push_str(
        "\nThis is an independent delegated conversation. Use your own assignments. \
Do not expect the parent history, credentials, or mounts.\n",
    );
    out
}

pub fn compose_parent_resume_prompt(
    plan_title: Option<&str>,
    plan_status: PlanState,
    node_id: &NodeId,
    node_title: Option<&str>,
    outcome: AttemptState,
    summary: &str,
) -> String {
    let title = plan_title.unwrap_or("Plan");
    let step = node_title.unwrap_or(node_id.as_str());
    let summary = if summary.trim().is_empty() {
        "(no summary)"
    } else {
        summary.trim()
    };
    format!(
        "A delegated plan step finished.\n\n\
         Plan: {title}\n\
         Status: {}\n\
         Step: {node_id} · {step}\n\
         Outcome: {}\n\
         Summary: {summary}\n\n\
         Verify the actual outcome against the user's request. \
         Update the shared wiki where useful. \
         Report what changed, what was published, and what remains unresolved. \
         Do not present a failed dependency or missing verification as success. \
         If the graph needs recovery, revise it.",
        plan_status.as_str(),
        outcome.as_str(),
    )
}

pub fn compact_result_summary(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.len() <= 400 {
        return trimmed.to_string();
    }
    let mut end = 400;
    while end > 0 && !trimmed.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &trimmed[..end])
}
