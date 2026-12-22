use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use anyhow::{Result, bail};

use crate::plans::types::describe_diagnostics;
use crate::plans::{PlanParse, PlanStep, parse_plan_bytes};
use crate::spaces::schema::sha256_hex;
use crate::types::{DispatchPlanRequest, InlinePlanNode};

pub struct PinnedPlanSource {
    pub source_path: Option<String>,
    pub source_revision: String,
    pub source_bytes: Vec<u8>,
    pub parse: PlanParse,
}

pub fn pin_plan_source(
    space_root: &Path,
    project_bindings: &HashMap<String, PathBuf>,
    req: &DispatchPlanRequest,
) -> Result<PinnedPlanSource> {
    if let Some(path) = req
        .source_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return pin_from_file(space_root, project_bindings, path);
    }
    if let Some(source) = req.source.as_deref() {
        return pin_from_bytes(None, source.as_bytes().to_vec());
    }
    if let Some(nodes) = req.nodes.as_ref() {
        return pin_from_nodes(req.title.as_deref(), req.goal.as_deref(), nodes);
    }
    bail!("dispatch requires source_path, source, or nodes");
}

fn pin_from_file(
    space_root: &Path,
    project_bindings: &HashMap<String, PathBuf>,
    rel: &str,
) -> Result<PinnedPlanSource> {
    let path = resolve_plan_file(space_root, project_bindings, rel)?;
    if !path.is_file() {
        bail!("plan file not found: {rel}");
    }
    let bytes = std::fs::read(&path)?;
    pin_from_bytes(Some(rel.to_string()), bytes)
}

fn resolve_plan_file(
    space_root: &Path,
    project_bindings: &HashMap<String, PathBuf>,
    rel: &str,
) -> Result<PathBuf> {
    let clean = confined_rel_path(rel)?;
    let mut comps = clean.components();
    if let Some(Component::Normal(first)) = comps.next()
        && first == "projects"
        && let Some(Component::Normal(alias)) = comps.next()
    {
        let alias = alias.to_string_lossy();
        let rest: PathBuf = comps.collect();
        if rest.as_os_str().is_empty() {
            bail!("plan path must name a file inside the project");
        }
        let base = project_bindings
            .get(alias.as_ref())
            .ok_or_else(|| anyhow::anyhow!("project '{alias}' is not bound on this machine"))?;
        return confined_join(base, &rest);
    }
    confined_join(space_root, &clean)
}

fn pin_from_bytes(source_path: Option<String>, bytes: Vec<u8>) -> Result<PinnedPlanSource> {
    let parse = parse_plan_bytes(&bytes);
    Ok(PinnedPlanSource {
        source_path,
        source_revision: sha256_hex(&bytes),
        source_bytes: bytes,
        parse,
    })
}

fn pin_from_nodes(
    title: Option<&str>,
    goal: Option<&str>,
    nodes: &[InlinePlanNode],
) -> Result<PinnedPlanSource> {
    let markdown = render_inline_plan(title, goal, nodes);
    pin_from_bytes(None, markdown.into_bytes())
}

fn render_inline_plan(title: Option<&str>, goal: Option<&str>, nodes: &[InlinePlanNode]) -> String {
    let title = title.unwrap_or("Delegated plan").trim();
    let goal = goal.unwrap_or("Complete the submitted nodes.").trim();
    let mut out = format!(
        "# {title}\n\n## Executive summary\n{goal}\n\n## Execution flow\n```polvo:flow\nversion: 1\nsteps:\n"
    );
    for node in nodes {
        let deps = node
            .depends_on
            .iter()
            .map(|d| d.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let mut extra = String::new();
        if let Some(detail) = &node.detail {
            extra.push_str(&format!(", detail: {}", yaml_quote(detail)));
        }
        if let Some(artifact) = &node.artifact {
            extra.push_str(&format!(", artifact: {}", yaml_quote(artifact)));
        }
        out.push_str(&format!(
            "  - {{ id: {}, phase: {}, agent: {}, title: {}{extra}, depends_on: [{deps}] }}\n",
            node.id,
            node.phase,
            node.agent,
            yaml_quote(&node.title)
        ));
    }
    out.push_str("```\n");
    out
}

/// A JSON string is a YAML double-quoted scalar, with newlines and quotes escaped.
fn yaml_quote(value: &str) -> String {
    serde_json::Value::from(value).to_string()
}

fn confined_rel_path(rel: &str) -> Result<PathBuf> {
    if rel.is_empty() || rel.contains('\0') {
        bail!("invalid plan path");
    }
    let p = Path::new(rel);
    if p.is_absolute() {
        bail!("plan path must be space-relative");
    }
    let mut clean = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => clean.push(seg),
            Component::CurDir => {}
            _ => bail!("plan path must stay inside the space"),
        }
    }
    if clean.as_os_str().is_empty() {
        bail!("invalid plan path");
    }
    Ok(clean)
}

fn confined_join(base: &Path, rel: &Path) -> Result<PathBuf> {
    let joined = base.join(rel);
    if !base.exists() {
        return Ok(joined);
    }
    let canon_base = std::fs::canonicalize(base)?;
    if joined.exists() || joined.symlink_metadata().is_ok() {
        let canon = std::fs::canonicalize(&joined)?;
        if !canon.starts_with(&canon_base) {
            bail!("plan path must stay inside the space");
        }
        return Ok(canon);
    }
    Ok(joined)
}

pub fn steps_from_parse(parse: &PlanParse) -> Result<Vec<PlanStep>> {
    if !parse.ok() {
        bail!(describe_diagnostics(&parse.diagnostics));
    }
    Ok(parse.steps.clone())
}
