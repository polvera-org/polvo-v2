use crate::types::{AgentId, NodeId};
use serde::{Deserialize, Serialize};

/// Maximum UTF-8 bytes accepted for a `.plan` document.
pub const MAX_PLAN_BYTES: usize = 256 * 1024;
/// Maximum UTF-8 bytes accepted for the `polvo:flow` YAML body.
pub const MAX_FLOW_BYTES: usize = 64 * 1024;
/// Inclusive step-count bounds, matching the document viewer.
pub const MIN_STEPS: usize = 1;
pub const MAX_STEPS: usize = 100;
pub const MAX_ID_LEN: usize = 64;
pub use crate::types::MAX_TITLE_LEN;
pub const MAX_DETAIL_LEN: usize = 8 * 1024;
pub const MAX_ARTIFACT_LEN: usize = 512;
pub const MAX_DEPENDS: usize = 100;
pub const FLOW_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlanPhase {
    Plan,
    Build,
    Review,
    Document,
}

impl PlanPhase {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "plan" => Some(Self::Plan),
            "build" => Some(Self::Build),
            "review" => Some(Self::Review),
            "document" => Some(Self::Document),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Plan => "plan",
            Self::Build => "build",
            Self::Review => "review",
            Self::Document => "document",
        }
    }
}

/// One work node from the portable plan. IDs are stable keys, not display names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanStep {
    pub id: NodeId,
    pub phase: PlanPhase,
    pub agent: AgentId,
    pub title: String,
    pub depends_on: Vec<NodeId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanDiagnostic {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

/// Why a plan was refused, in words: each message with its code.
pub fn describe_diagnostics(diagnostics: &[PlanDiagnostic]) -> String {
    let parts: Vec<String> = diagnostics
        .iter()
        .map(|d| format!("{} ({})", d.message, d.code))
        .collect();
    format!("invalid plan graph: {}", parts.join("; "))
}

impl PlanDiagnostic {
    pub fn error(
        code: &'static str,
        message: impl Into<String>,
        field: Option<&str>,
        fix: impl Into<String>,
    ) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            field: field.map(str::to_string),
            fix: Some(fix.into()),
        }
    }
}

/// Structured parse of a `.plan` file. Parsing never schedules work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanParse {
    pub title: Option<String>,
    pub summary: Option<String>,
    pub version: Option<u32>,
    pub steps: Vec<PlanStep>,
    pub diagnostics: Vec<PlanDiagnostic>,
}

impl PlanParse {
    pub fn ok(&self) -> bool {
        self.diagnostics.is_empty() && self.title.is_some() && !self.steps.is_empty()
    }

    pub fn has_code(&self, code: &str) -> bool {
        self.diagnostics.iter().any(|d| d.code == code)
    }
}

pub fn is_stable_id(value: &str) -> bool {
    if value.is_empty() || value.len() > MAX_ID_LEN {
        return false;
    }
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return false;
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}
