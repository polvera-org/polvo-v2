use serde::Deserialize;

use super::graph::validate_graph;
use super::types::{
    FLOW_VERSION, MAX_ARTIFACT_LEN, MAX_DEPENDS, MAX_DETAIL_LEN, MAX_FLOW_BYTES, MAX_STEPS,
    MAX_TITLE_LEN, MIN_STEPS, PlanDiagnostic, PlanPhase, PlanStep, is_stable_id,
};
use crate::types::{AgentId, NodeId};

#[derive(Debug, Deserialize)]
struct FlowYaml {
    version: Option<serde_yaml::Value>,
    steps: Option<Vec<StepYaml>>,
}

#[derive(Debug, Deserialize)]
struct StepYaml {
    id: Option<String>,
    phase: Option<String>,
    agent: Option<String>,
    title: Option<String>,
    depends_on: Option<Vec<String>>,
    detail: Option<String>,
    artifact: Option<String>,
}

pub struct FlowParse {
    pub version: Option<u32>,
    pub steps: Vec<PlanStep>,
}

pub fn parse_flow_yaml(source: &str, diagnostics: &mut Vec<PlanDiagnostic>) -> FlowParse {
    if source.len() > MAX_FLOW_BYTES {
        diagnostics.push(PlanDiagnostic::error(
            "oversized_input",
            format!(
                "The polvo:flow block is {} bytes; the limit is {MAX_FLOW_BYTES}.",
                source.len()
            ),
            Some("polvo:flow"),
            "Shorten the flow YAML.",
        ));
        return FlowParse {
            version: None,
            steps: Vec::new(),
        };
    }

    if contains_yaml_alias(source) {
        diagnostics.push(PlanDiagnostic::error(
            "malformed_yaml",
            "YAML anchors and aliases are not allowed in polvo:flow.",
            Some("polvo:flow"),
            "Write each step out in full without &anchors or *aliases.",
        ));
        return FlowParse {
            version: None,
            steps: Vec::new(),
        };
    }

    let parsed: FlowYaml = match serde_yaml::from_str(source) {
        Ok(value) => value,
        Err(err) => {
            diagnostics.push(yaml_error(err));
            return FlowParse {
                version: None,
                steps: Vec::new(),
            };
        }
    };

    let version = read_version(parsed.version.as_ref(), diagnostics);
    let raw_steps = match parsed.steps {
        Some(steps) => steps,
        None => {
            diagnostics.push(PlanDiagnostic::error(
                "invalid_steps",
                "polvo:flow must include a steps list.",
                Some("steps"),
                "Add steps: with 1–100 work nodes.",
            ));
            return FlowParse {
                version,
                steps: Vec::new(),
            };
        }
    };

    if raw_steps.len() < MIN_STEPS || raw_steps.len() > MAX_STEPS {
        diagnostics.push(PlanDiagnostic::error(
            if raw_steps.len() > MAX_STEPS {
                "oversized_input"
            } else {
                "invalid_steps"
            },
            format!(
                "Provide {MIN_STEPS}–{MAX_STEPS} steps; found {}.",
                raw_steps.len()
            ),
            Some("steps"),
            "Keep the plan between 1 and 100 steps.",
        ));
        if raw_steps.len() > MAX_STEPS {
            return FlowParse {
                version,
                steps: Vec::new(),
            };
        }
    }

    let mut steps = Vec::new();
    for (index, raw) in raw_steps.into_iter().enumerate() {
        if let Some(step) = validate_step(index, raw, diagnostics) {
            steps.push(step);
        }
    }
    validate_graph(&steps, diagnostics);
    FlowParse { version, steps }
}

fn read_version(
    value: Option<&serde_yaml::Value>,
    diagnostics: &mut Vec<PlanDiagnostic>,
) -> Option<u32> {
    match value {
        Some(serde_yaml::Value::Number(n)) if n.as_u64() == Some(u64::from(FLOW_VERSION)) => {
            Some(FLOW_VERSION)
        }
        Some(other) => {
            diagnostics.push(PlanDiagnostic::error(
                "unknown_version",
                format!("Unknown flow version {other:?}; expected {FLOW_VERSION}."),
                Some("version"),
                "Set version: 1.",
            ));
            None
        }
        None => {
            diagnostics.push(PlanDiagnostic::error(
                "unknown_version",
                "polvo:flow is missing version.",
                Some("version"),
                "Set version: 1.",
            ));
            None
        }
    }
}

fn validate_step(
    index: usize,
    raw: StepYaml,
    diagnostics: &mut Vec<PlanDiagnostic>,
) -> Option<PlanStep> {
    let field = format!("steps[{index}]");
    let id = NodeId::from(required_id(raw.id.as_deref(), "id", &field, diagnostics)?);
    let agent = AgentId::from(required_id(
        raw.agent.as_deref(),
        "agent",
        &field,
        diagnostics,
    )?);
    let title = required_title(raw.title.as_deref(), &field, diagnostics)?;
    let phase = match raw.phase.as_deref().and_then(PlanPhase::parse) {
        Some(phase) => phase,
        None => {
            diagnostics.push(PlanDiagnostic::error(
                "invalid_phase",
                format!(
                    "Step `{id}` has invalid phase `{}`.",
                    raw.phase.as_deref().unwrap_or("")
                ),
                Some("phase"),
                "Use phase plan, build, review, or document.",
            ));
            return None;
        }
    };
    let depends_on = match raw.depends_on {
        Some(deps) => deps,
        None => {
            diagnostics.push(PlanDiagnostic::error(
                "invalid_step",
                format!("Step `{id}` is missing depends_on."),
                Some("depends_on"),
                "Set depends_on to a list of predecessor step ids, or [].",
            ));
            return None;
        }
    };
    if depends_on.len() > MAX_DEPENDS {
        diagnostics.push(PlanDiagnostic::error(
            "oversized_input",
            format!("Step `{id}` lists more than {MAX_DEPENDS} dependencies."),
            Some("depends_on"),
            "Reduce the depends_on list.",
        ));
        return None;
    }
    for dep in &depends_on {
        if !is_stable_id(dep) {
            diagnostics.push(PlanDiagnostic::error(
                "invalid_id",
                format!("Step `{id}` depends on `{dep}`, which is not a stable step id."),
                Some("depends_on"),
                "Use stable ids such as scope or verify, not display names.",
            ));
            return None;
        }
    }
    let detail = optional_text(raw.detail, "detail", &id, MAX_DETAIL_LEN, diagnostics)?;
    let artifact = optional_artifact(raw.artifact, &id, diagnostics)?;
    Some(PlanStep {
        id,
        phase,
        agent,
        title,
        depends_on: depends_on.into_iter().map(NodeId::from).collect(),
        detail,
        artifact,
    })
}

fn required_id(
    value: Option<&str>,
    name: &str,
    field: &str,
    diagnostics: &mut Vec<PlanDiagnostic>,
) -> Option<String> {
    let Some(raw) = value.map(str::trim).filter(|s| !s.is_empty()) else {
        diagnostics.push(PlanDiagnostic::error(
            "invalid_id",
            format!("{field} is missing a stable {name}."),
            Some(name),
            "Use a stable id such as polvo or scope, not a display name.",
        ));
        return None;
    };
    if !is_stable_id(raw) {
        diagnostics.push(PlanDiagnostic::error(
            "invalid_id",
            format!("`{raw}` is not a stable {name}."),
            Some(name),
            "Use lowercase letters, digits, hyphen, or underscore.",
        ));
        return None;
    }
    Some(raw.to_string())
}

fn required_title(
    value: Option<&str>,
    field: &str,
    diagnostics: &mut Vec<PlanDiagnostic>,
) -> Option<String> {
    let Some(title) = value.map(str::trim).filter(|s| !s.is_empty()) else {
        diagnostics.push(PlanDiagnostic::error(
            "invalid_step",
            format!("{field} is missing a title."),
            Some("title"),
            "Give the step a short display title.",
        ));
        return None;
    };
    if title.len() > MAX_TITLE_LEN {
        diagnostics.push(PlanDiagnostic::error(
            "oversized_input",
            format!("{field} title exceeds {MAX_TITLE_LEN} bytes."),
            Some("title"),
            "Shorten the step title.",
        ));
        return None;
    }
    Some(title.to_string())
}

fn optional_text(
    value: Option<String>,
    name: &str,
    step_id: &NodeId,
    max: usize,
    diagnostics: &mut Vec<PlanDiagnostic>,
) -> Option<Option<String>> {
    match value {
        None => Some(None),
        Some(text) if text.trim().is_empty() => {
            diagnostics.push(PlanDiagnostic::error(
                "invalid_step",
                format!("Step `{step_id}` has an empty {name}."),
                Some(name),
                format!("Omit {name} or provide non-empty text."),
            ));
            None
        }
        Some(text) if text.len() > max => {
            diagnostics.push(PlanDiagnostic::error(
                "oversized_input",
                format!("Step `{step_id}` {name} exceeds {max} bytes."),
                Some(name),
                format!("Shorten {name}."),
            ));
            None
        }
        Some(text) => Some(Some(text)),
    }
}

fn optional_artifact(
    value: Option<String>,
    step_id: &NodeId,
    diagnostics: &mut Vec<PlanDiagnostic>,
) -> Option<Option<String>> {
    let text = optional_text(value, "artifact", step_id, MAX_ARTIFACT_LEN, diagnostics)?;
    if let Some(path) = text.as_deref()
        && !is_space_relative(path)
    {
        diagnostics.push(PlanDiagnostic::error(
            "invalid_artifact",
            format!("Step `{step_id}` artifact `{path}` is not a space-relative path."),
            Some("artifact"),
            "Use a space-relative evidence path without .. or a URL.",
        ));
        return None;
    }
    Some(text)
}

fn is_space_relative(path: &str) -> bool {
    let trimmed = path.trim();
    if trimmed.is_empty() || trimmed.starts_with('/') || trimmed.contains("://") {
        return false;
    }
    !trimmed.split(['/', '\\']).any(|part| part == "..")
}

fn yaml_error(err: serde_yaml::Error) -> PlanDiagnostic {
    let message = err.to_string();
    if message.contains("duplicate") {
        PlanDiagnostic::error(
            "duplicate_key",
            format!("Duplicate YAML key in polvo:flow: {message}"),
            Some("polvo:flow"),
            "Keep each YAML key once.",
        )
    } else {
        PlanDiagnostic::error(
            "malformed_yaml",
            format!("Invalid flow YAML: {message}"),
            Some("polvo:flow"),
            "Fix indentation and field names in the polvo:flow block.",
        )
    }
}

fn contains_yaml_alias(source: &str) -> bool {
    for line in source.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') {
            continue;
        }
        if trimmed.contains(" *") || trimmed.contains(": *") || trimmed.contains("- *") {
            return true;
        }
        if trimmed.contains(" &") || trimmed.contains(": &") || trimmed.contains("- &") {
            return true;
        }
    }
    false
}
