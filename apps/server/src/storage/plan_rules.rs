//! What happens to a plan when a step finishes, is retried, or the plan is cancelled or revised.
//! Plain functions: storage loads the plan, calls one of these and writes the result.

use anyhow::{Result, bail};

use crate::types::{
    AttemptState, MAX_PLAN_ATTEMPTS, NodeId, NodeState, PlanAttemptRecord, PlanNodeSnapshot,
    PlanRunSnapshot, PlanState, RevisePlanCommit,
};

/// A step that has not started is ready when every step it depends on succeeded.
pub fn refresh_ready(nodes: &mut [PlanNodeSnapshot]) {
    for i in 0..nodes.len() {
        if !matches!(nodes[i].state, NodeState::Blocked | NodeState::Ready) {
            continue;
        }
        let ready = nodes[i].depends_on.iter().all(|dep| {
            nodes
                .iter()
                .any(|n| n.node_id == *dep && n.state == NodeState::Succeeded)
        });
        nodes[i].state = if ready {
            NodeState::Ready
        } else {
            NodeState::Blocked
        };
    }
}

fn plan_state(nodes: &[PlanNodeSnapshot]) -> PlanState {
    let any = |state| nodes.iter().any(|n| n.state == state);
    if any(NodeState::Running) || any(NodeState::Ready) {
        PlanState::Running
    } else if any(NodeState::Failed) {
        PlanState::Failed
    } else if any(NodeState::Blocked) {
        PlanState::Running
    } else if any(NodeState::Succeeded) {
        PlanState::Succeeded
    } else {
        PlanState::Cancelled
    }
}

fn refresh(plan: &mut PlanRunSnapshot) {
    refresh_ready(&mut plan.nodes);
    plan.status = plan_state(&plan.nodes);
}

/// Ends one try at a step. Returns the state to store for the try.
pub fn finish_attempt(
    plan: &mut PlanRunSnapshot,
    attempt: &PlanAttemptRecord,
    state: AttemptState,
) -> AttemptState {
    let cancelled = plan.status == PlanState::Cancelled;
    let state = if cancelled {
        AttemptState::Cancelled
    } else {
        state
    };
    if let Some(node) = plan
        .nodes
        .iter_mut()
        .find(|n| n.node_id == attempt.node_id && n.attempt_id.as_ref() == Some(&attempt.id))
    {
        node.state = match state {
            AttemptState::Succeeded => NodeState::Succeeded,
            AttemptState::Cancelled => NodeState::Cancelled,
            _ => NodeState::Failed,
        };
    }
    if !cancelled {
        refresh(plan);
    }
    state
}

/// Makes a failed step start again. `attempts` is how many times it has been tried.
pub fn retry(
    plan: &mut PlanRunSnapshot,
    node_id: &NodeId,
    expected_revision: Option<u32>,
    attempts: u32,
) -> Result<()> {
    if plan.status == PlanState::Cancelled {
        bail!("cancelled plan runs cannot retry nodes");
    }
    if expected_revision.is_some_and(|expected| expected != plan.graph_revision) {
        bail!("stale graph revision");
    }
    let Some(node) = plan.nodes.iter_mut().find(|n| n.node_id == *node_id) else {
        bail!("plan node not found");
    };
    if node.state != NodeState::Failed {
        bail!("only failed nodes can be retried");
    }
    if attempts >= MAX_PLAN_ATTEMPTS {
        bail!("retry limit reached");
    }
    node.state = NodeState::Blocked;
    node.attempt_id = None;
    node.child_thread_id = None;
    node.child_run_id = None;
    refresh(plan);
    Ok(())
}

/// Stops every step that has not ended. Steps that succeeded or failed keep their result.
pub fn cancel(plan: &mut PlanRunSnapshot) {
    plan.status = PlanState::Cancelled;
    for node in &mut plan.nodes {
        if matches!(
            node.state,
            NodeState::Blocked | NodeState::Ready | NodeState::Running
        ) {
            node.state = NodeState::Cancelled;
        }
    }
}

pub fn check_can_revise(plan: &PlanRunSnapshot, expected_revision: u32) -> Result<()> {
    if plan.status == PlanState::Cancelled {
        bail!("cancelled plan runs cannot be revised");
    }
    if plan.graph_revision != expected_revision {
        bail!("stale graph revision");
    }
    Ok(())
}

/// Replaces the steps of a live plan. Steps that succeeded, run or were cancelled stay as they are.
pub fn revise(plan: &mut PlanRunSnapshot, commit: &RevisePlanCommit) -> Result<()> {
    check_can_revise(plan, commit.expected_graph_revision)?;
    check_kept_steps(&plan.nodes, commit)?;
    plan.nodes = commit
        .nodes
        .iter()
        .map(|next| {
            let current = plan.nodes.iter().find(|n| n.node_id == next.node_id);
            current.map_or_else(
                || next.clone(),
                |current| revise_step(current, next, commit),
            )
        })
        .collect();
    plan.graph_revision += 1;
    refresh(plan);
    Ok(())
}

fn check_kept_steps(current: &[PlanNodeSnapshot], commit: &RevisePlanCommit) -> Result<()> {
    let cancelled = &commit.cancelled_nodes;
    if let Some(id) = cancelled
        .iter()
        .find(|id| !current.iter().any(|n| n.node_id == **id))
    {
        bail!("cancelled node `{id}` is not in the current plan");
    }
    for node in current {
        let id = &node.node_id;
        let next = commit.nodes.iter().find(|n| n.node_id == *id);
        match node.state {
            NodeState::Succeeded => {
                let Some(next) = next else {
                    bail!("succeeded node `{id}` cannot be removed");
                };
                if !same_work(node, next) || next.title != node.title {
                    bail!("succeeded node `{id}` cannot be rewritten");
                }
            }
            NodeState::Running if !cancelled.contains(id) => {
                let Some(next) = next else {
                    bail!("running node `{id}` cannot be omitted without explicit cancellation");
                };
                if !same_work(node, next) {
                    bail!("running node `{id}` cannot be rewritten without explicit cancellation");
                }
            }
            _ => {}
        }
    }
    if current
        .iter()
        .any(|n| n.state != NodeState::Running && cancelled.contains(&n.node_id))
    {
        bail!("only running nodes can be cancelled during revision");
    }
    Ok(())
}

fn same_work(a: &PlanNodeSnapshot, b: &PlanNodeSnapshot) -> bool {
    a.agent_id == b.agent_id && a.depends_on == b.depends_on
}

fn revise_step(
    current: &PlanNodeSnapshot,
    next: &PlanNodeSnapshot,
    commit: &RevisePlanCommit,
) -> PlanNodeSnapshot {
    match current.state {
        _ if commit.cancelled_nodes.contains(&current.node_id) => PlanNodeSnapshot {
            state: NodeState::Cancelled,
            ..current.clone()
        },
        NodeState::Succeeded | NodeState::Running | NodeState::Cancelled => current.clone(),
        NodeState::Failed if same_work(current, next) => PlanNodeSnapshot {
            state: NodeState::Failed,
            attempt_id: current.attempt_id.clone(),
            child_thread_id: current.child_thread_id.clone(),
            child_run_id: current.child_run_id.clone(),
            ..next.clone()
        },
        _ => next.clone(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::NodeState::*;
    use super::*;

    fn step(id: &str, state: NodeState, depends_on: &[&str]) -> PlanNodeSnapshot {
        serde_json::from_value(json!({
            "node_id": id, "phase": "build", "agent_id": "ada", "title": id, "state": state,
            "depends_on": depends_on, "attempt_id": format!("try_{id}"), "depth": 1, "ancestry": [],
        }))
        .unwrap()
    }

    fn plan(nodes: Vec<PlanNodeSnapshot>) -> PlanRunSnapshot {
        serde_json::from_value(json!({
            "v": 1, "plan_run_id": "plan", "space_id": "space", "operation_id": "op",
            "dispatcher_agent_id": "polvo", "root_agent_id": "polvo", "ancestry": [], "depth": 0,
            "source_revision": "rev", "graph_revision": 1, "status": "running", "nodes": nodes,
            "created_at": "", "updated_at": "",
        }))
        .unwrap()
    }

    fn attempt(node_id: &str) -> PlanAttemptRecord {
        PlanAttemptRecord {
            id: format!("try_{node_id}").into(),
            space_id: "space".into(),
            plan_run_id: "plan".into(),
            node_id: node_id.into(),
            attempt_number: 1,
            child_thread_id: None,
            child_run_id: None,
            state: AttemptState::Running,
            result_summary: None,
        }
    }

    fn revision(nodes: Vec<PlanNodeSnapshot>, cancelled: &[&str]) -> RevisePlanCommit {
        RevisePlanCommit {
            space_id: "space".into(),
            plan_run_id: "plan".into(),
            operation_id: "op_2".into(),
            expected_graph_revision: 1,
            reason: "because".to_string(),
            nodes,
            cancelled_nodes: cancelled.iter().map(|id| (*id).into()).collect(),
        }
    }

    fn states(plan: &PlanRunSnapshot) -> Vec<NodeState> {
        plan.nodes.iter().map(|n| n.state).collect()
    }

    fn message<T: std::fmt::Debug>(result: Result<T>) -> String {
        result.unwrap_err().to_string()
    }

    #[test]
    fn a_step_is_ready_when_all_its_dependencies_succeeded() {
        let mut nodes = [
            step("done", Succeeded, &[]),
            step("bad", Failed, &[]),
            step("free", Blocked, &[]),
            step("next", Blocked, &["done"]),
            step("waits", Ready, &["done", "bad"]),
            step("unknown", Blocked, &["missing"]),
        ];
        refresh_ready(&mut nodes);
        let states = nodes.map(|n| n.state);
        assert_eq!(states, [Succeeded, Failed, Ready, Ready, Blocked, Blocked]);
    }

    #[test]
    fn the_plan_state_follows_its_steps() {
        for (states, expected) in [
            (vec![Failed, Running], PlanState::Running),
            (vec![Failed, Ready], PlanState::Running),
            (vec![Failed, Blocked], PlanState::Failed),
            (vec![Succeeded, Blocked], PlanState::Running),
            (vec![Succeeded, Cancelled], PlanState::Succeeded),
            (vec![Cancelled, Cancelled], PlanState::Cancelled),
        ] {
            let nodes: Vec<_> = states.iter().map(|s| step("a", *s, &[])).collect();
            assert_eq!(plan_state(&nodes), expected, "{states:?}");
        }
    }

    #[test]
    fn a_finished_try_ends_its_step_and_frees_the_next_one() {
        let steps = || vec![step("a", Running, &[]), step("b", Blocked, &["a"])];

        let mut done = plan(steps());
        let stored = finish_attempt(&mut done, &attempt("a"), AttemptState::Succeeded);
        assert_eq!(stored, AttemptState::Succeeded);
        assert_eq!(states(&done), [Succeeded, Ready]);

        let mut stopped = plan(steps());
        let stored = finish_attempt(&mut stopped, &attempt("a"), AttemptState::Interrupted);
        assert_eq!(stored, AttemptState::Interrupted);
        assert_eq!(states(&stopped), [Failed, Blocked]);
        assert_eq!(stopped.status, PlanState::Failed);
    }

    #[test]
    fn a_late_try_does_not_change_a_step_that_has_a_newer_one() {
        let mut plan = plan(vec![step("a", Running, &[])]);
        plan.nodes[0].attempt_id = Some("try_newer".into());
        finish_attempt(&mut plan, &attempt("a"), AttemptState::Failed);
        assert_eq!(states(&plan), [Running]);
    }

    #[test]
    fn cancel_stops_open_steps_and_stays_final() {
        let mut plan = plan(vec![
            step("a", Succeeded, &[]),
            step("b", Failed, &[]),
            step("c", Running, &[]),
            step("d", Ready, &[]),
            step("e", Blocked, &["c"]),
        ]);
        cancel(&mut plan);
        let stopped = [Succeeded, Failed, Cancelled, Cancelled, Cancelled];
        assert_eq!(states(&plan), stopped);

        let stored = finish_attempt(&mut plan, &attempt("c"), AttemptState::Succeeded);
        assert_eq!(stored, AttemptState::Cancelled);
        assert_eq!(states(&plan), stopped);
        assert_eq!(plan.status, PlanState::Cancelled);
    }

    #[test]
    fn retry_starts_a_failed_step_again() {
        let mut plan = plan(vec![step("a", Failed, &[]), step("b", Blocked, &["a"])]);
        plan.status = PlanState::Failed;
        retry(&mut plan, &"a".into(), Some(1), MAX_PLAN_ATTEMPTS - 1).unwrap();
        assert_eq!(states(&plan), [Ready, Blocked]);
        assert_eq!(plan.nodes[0].attempt_id, None);
        assert_eq!(plan.status, PlanState::Running);
    }

    #[test]
    fn retry_is_refused() {
        let mut plan = plan(vec![step("a", Failed, &[]), step("b", Blocked, &["a"])]);
        let mut refused = |id: &str, revision, attempts| {
            message(retry(&mut plan, &id.into(), revision, attempts))
        };
        assert_eq!(refused("a", Some(2), 1), "stale graph revision");
        assert_eq!(refused("x", None, 0), "plan node not found");
        assert_eq!(refused("b", None, 0), "only failed nodes can be retried");
        assert_eq!(refused("a", None, MAX_PLAN_ATTEMPTS), "retry limit reached");
        cancel(&mut plan);
        assert_eq!(
            message(retry(&mut plan, &"a".into(), None, 1)),
            "cancelled plan runs cannot retry nodes"
        );
    }

    #[test]
    fn a_revision_replaces_open_steps_and_keeps_results() {
        let mut plan = plan(vec![
            step("done", Succeeded, &[]),
            step("bad", Failed, &[]),
            step("worse", Failed, &[]),
            step("busy", Running, &[]),
            step("gone", Blocked, &["bad"]),
        ]);
        let mut new = step("new", Blocked, &["done"]);
        new.attempt_id = None;
        let mut worse = step("worse", Blocked, &["done"]);
        worse.attempt_id = None;
        let nodes = vec![
            step("done", Blocked, &[]),
            step("bad", Blocked, &[]),
            worse,
            step("busy", Blocked, &[]),
            new,
        ];
        revise(&mut plan, &revision(nodes, &["busy"])).unwrap();
        assert_eq!(plan.graph_revision, 2);
        assert_eq!(states(&plan), [Succeeded, Failed, Ready, Cancelled, Ready]);
        assert_eq!(plan.nodes[1].attempt_id, Some("try_bad".into()));
        assert_eq!(plan.nodes[2].attempt_id, None);
    }

    #[test]
    fn a_revision_is_refused() {
        let mut plan = plan(vec![
            step("done", Succeeded, &[]),
            step("busy", Running, &[]),
        ]);
        let same = plan.nodes.clone();
        let mut renamed = same.clone();
        renamed[0].title = "other".to_string();
        let mut rewired = same.clone();
        rewired[1].depends_on = vec!["done".into()];

        for (nodes, cancelled, expected) in [
            (
                same.clone(),
                vec!["x"],
                "cancelled node `x` is not in the current plan",
            ),
            (
                same[1..].to_vec(),
                vec![],
                "succeeded node `done` cannot be removed",
            ),
            (renamed, vec![], "succeeded node `done` cannot be rewritten"),
            (
                same[..1].to_vec(),
                vec![],
                "running node `busy` cannot be omitted without explicit cancellation",
            ),
            (
                rewired,
                vec![],
                "running node `busy` cannot be rewritten without explicit cancellation",
            ),
            (
                same.clone(),
                vec!["done"],
                "only running nodes can be cancelled during revision",
            ),
        ] {
            let refused = revise(&mut plan, &revision(nodes, &cancelled));
            assert_eq!(message(refused), expected);
        }

        assert_eq!(message(check_can_revise(&plan, 2)), "stale graph revision");
        cancel(&mut plan);
        assert_eq!(
            message(check_can_revise(&plan, 1)),
            "cancelled plan runs cannot be revised"
        );
    }
}
