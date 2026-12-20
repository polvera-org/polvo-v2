//! Portable `.plan` parser.
//!
//! A plan file is UTF-8 Markdown with one top-level `polvo:flow` YAML fence.
//! Parsing treats the file as data: it does not dispatch agents, grant access,
//! or schedule work.

mod complete;
mod control;
mod dispatch;
mod flow;
mod graph;
mod launch;
mod markdown;
mod prompt;
mod resume;
mod revise;
mod source;
mod types;
mod validate;

pub use control::{
    cancel_plan_run, reconcile_interrupted_plans, retry_plan_node, schedule_spaces_after_restart,
};
pub use dispatch::{default_dispatcher, dispatch_plan};
pub use launch::schedule_ready_work;
pub use resume::{drain_parent_resumes, resume_parents_after_restart};
pub use revise::revise_plan;
pub use types::{
    FLOW_VERSION, MAX_FLOW_BYTES, MAX_PLAN_BYTES, MAX_STEPS, MIN_STEPS, PlanDiagnostic, PlanParse,
    PlanPhase, PlanStep, is_stable_id,
};

use flow::parse_flow_yaml;
use markdown::scan_plan_markdown;
use types::PlanDiagnostic as Diagnostic;

use crate::runtime::plan_tools::{PlanCall, PlanChange};
use crate::turns::{TurnHooks, Turns};
use crate::types::PlanRunSnapshot;

/// What plans do when a turn ends, and when an agent changes a plan during its turn.
pub const TURN_HOOKS: TurnHooks = TurnHooks {
    after_turn: |turns, turn| Box::pin(complete::after_turn(turns, turn)),
    change_plan,
};

fn change_plan(turns: &Turns, call: PlanCall<'_>) -> anyhow::Result<PlanRunSnapshot> {
    let PlanCall {
        space_id,
        space_root,
        agent_id,
        change,
    } = call;
    match change {
        PlanChange::Dispatch(req) => dispatch_plan(turns, space_id, space_root, agent_id, &req),
        PlanChange::Revise { plan_run_id, req } => {
            revise_plan(turns, space_id, space_root, agent_id, &plan_run_id, &req)
        }
    }
}

/// Parse a `.plan` document. The result always includes diagnostics; `ok()` is
/// true only when the graph is valid and ready to be stored or later scheduled.
pub fn parse_plan(source: &str) -> PlanParse {
    let mut diagnostics = Vec::new();

    if source.len() > MAX_PLAN_BYTES {
        diagnostics.push(Diagnostic::error(
            "oversized_input",
            format!(
                "Plan is {} bytes; the limit is {MAX_PLAN_BYTES}.",
                source.len()
            ),
            None,
            "Shorten the plan document.",
        ));
        return PlanParse {
            title: None,
            summary: None,
            version: None,
            steps: Vec::new(),
            diagnostics,
        };
    }

    if source.contains('\0') {
        diagnostics.push(Diagnostic::error(
            "malformed_markdown",
            "Plan contains a NUL byte.",
            None,
            "Save the plan as plain UTF-8 Markdown.",
        ));
    }

    let scanned = scan_plan_markdown(source);
    let title = match scanned.titles.as_slice() {
        [one] => Some(one.clone()),
        [] => {
            diagnostics.push(Diagnostic::error(
                "missing_title",
                "Give the plan one top-level Markdown title (# Title).",
                Some("title"),
                "Add a single H1 heading.",
            ));
            None
        }
        _ => {
            diagnostics.push(Diagnostic::error(
                "multiple_titles",
                "Give the plan one top-level Markdown title (# Title).",
                Some("title"),
                "Keep a single H1 heading.",
            ));
            scanned.titles.first().cloned()
        }
    };

    match scanned.flow_blocks.as_slice() {
        [] => {
            diagnostics.push(Diagnostic::error(
                "missing_flow",
                "Include exactly one top-level polvo:flow code block.",
                Some("polvo:flow"),
                "Add one fenced block labeled polvo:flow.",
            ));
            PlanParse {
                title,
                summary: scanned.summary,
                version: None,
                steps: Vec::new(),
                diagnostics,
            }
        }
        [flow] => {
            let parsed = parse_flow_yaml(flow, &mut diagnostics);
            PlanParse {
                title,
                summary: scanned.summary,
                version: parsed.version,
                steps: parsed.steps,
                diagnostics,
            }
        }
        _ => {
            diagnostics.push(Diagnostic::error(
                "multiple_flows",
                "Include exactly one top-level polvo:flow code block.",
                Some("polvo:flow"),
                "Keep a single polvo:flow fence; extra flow blocks are rejected.",
            ));
            PlanParse {
                title,
                summary: scanned.summary,
                version: None,
                steps: Vec::new(),
                diagnostics,
            }
        }
    }
}

/// Parse plan bytes. Invalid UTF-8 is rejected before Markdown scanning.
pub fn parse_plan_bytes(bytes: &[u8]) -> PlanParse {
    match std::str::from_utf8(bytes) {
        Ok(source) => parse_plan(source),
        Err(_) => PlanParse {
            title: None,
            summary: None,
            version: None,
            steps: Vec::new(),
            diagnostics: vec![Diagnostic::error(
                "invalid_utf8",
                "Plan files must be UTF-8 Markdown.",
                None,
                "Re-save the .plan file as UTF-8.",
            )],
        },
    }
}
