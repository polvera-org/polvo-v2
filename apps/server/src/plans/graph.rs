use std::collections::{HashMap, HashSet};

use super::types::{PlanDiagnostic, PlanStep};

pub fn validate_graph(steps: &[PlanStep], diagnostics: &mut Vec<PlanDiagnostic>) {
    let mut seen = HashSet::new();
    for step in steps {
        if !seen.insert(step.id.as_str()) {
            diagnostics.push(PlanDiagnostic::error(
                "duplicate_step_id",
                format!("Duplicate step id `{}`.", step.id),
                Some("steps.id"),
                "Give every step a unique stable id.",
            ));
        }
    }

    let ids: HashSet<&str> = steps.iter().map(|s| s.id.as_str()).collect();
    for step in steps {
        let mut dep_seen = HashSet::new();
        for dep in &step.depends_on {
            if !dep_seen.insert(dep.as_str()) {
                diagnostics.push(PlanDiagnostic::error(
                    "duplicate_dependency",
                    format!(
                        "Step `{}` lists dependency `{dep}` more than once.",
                        step.id
                    ),
                    Some("depends_on"),
                    "List each predecessor once.",
                ));
            }
            if !ids.contains(dep.as_str()) {
                diagnostics.push(PlanDiagnostic::error(
                    "missing_reference",
                    format!(
                        "Step `{}` depends on `{dep}`, which is not a step in this plan.",
                        step.id
                    ),
                    Some("depends_on"),
                    "Point depends_on at existing step ids.",
                ));
            }
        }
    }

    if let Some(cycle) = find_cycle(steps) {
        diagnostics.push(PlanDiagnostic::error(
            "cycle",
            format!("Plan steps form a cycle involving `{cycle}`."),
            Some("depends_on"),
            "Remove circular depends_on edges. depends_on is a work dependency, not a delegation tree.",
        ));
    }
}

fn find_cycle(steps: &[PlanStep]) -> Option<String> {
    let ids: HashSet<&str> = steps.iter().map(|s| s.id.as_str()).collect();
    let mut incoming: HashMap<&str, usize> = ids.iter().map(|id| (*id, 0)).collect();
    let mut outgoing: HashMap<&str, Vec<&str>> = ids.iter().map(|id| (*id, Vec::new())).collect();

    for step in steps {
        for dep in &step.depends_on {
            if ids.contains(dep.as_str()) && dep != &step.id {
                outgoing
                    .get_mut(dep.as_str())
                    .unwrap()
                    .push(step.id.as_str());
                *incoming.get_mut(step.id.as_str()).unwrap() += 1;
            } else if dep == &step.id {
                return Some(step.id.clone());
            }
        }
    }

    let mut ready: Vec<&str> = incoming
        .iter()
        .filter(|(_, n)| **n == 0)
        .map(|(id, _)| *id)
        .collect();
    let mut seen = 0usize;
    while let Some(id) = ready.pop() {
        seen += 1;
        if let Some(nexts) = outgoing.get(id) {
            for next in nexts {
                let count = incoming.get_mut(next).unwrap();
                *count -= 1;
                if *count == 0 {
                    ready.push(*next);
                }
            }
        }
    }
    if seen == ids.len() {
        None
    } else {
        incoming
            .into_iter()
            .find(|(_, n)| *n > 0)
            .map(|(id, _)| id.to_string())
    }
}
