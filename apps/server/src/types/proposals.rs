use crate::types::{AgentId, ProposalId, RunId, SpaceId, ThreadId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProposalState {
    Pending,
    Applied,
    Rejected,
    Steered,
    Superseded,
}

impl ProposalState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Applied => "applied",
            Self::Rejected => "rejected",
            Self::Steered => "steered",
            Self::Superseded => "superseded",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "pending" => Some(Self::Pending),
            "applied" => Some(Self::Applied),
            "rejected" => Some(Self::Rejected),
            "steered" => Some(Self::Steered),
            "superseded" => Some(Self::Superseded),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProposalFileRecord {
    pub path: String,
    pub base_revision: String,
    pub proposed_text: String,
    pub diff_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProposalRecord {
    pub id: ProposalId,
    pub space_id: SpaceId,
    pub agent_id: AgentId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<ThreadId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
    pub group_id: String,
    pub state: ProposalState,
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steer_feedback: Option<String>,
    pub requested_access: Vec<String>,
    pub files: Vec<ProposalFileRecord>,
    pub created_at: String,
    pub updated_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved_at: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewProposalFile {
    pub path: String,
    pub base_revision: String,
    pub proposed_bytes: Vec<u8>,
    pub diff_text: String,
}

#[derive(Debug, Clone)]
pub struct NewProposal {
    pub space_id: SpaceId,
    pub agent_id: AgentId,
    pub thread_id: Option<ThreadId>,
    pub run_id: Option<RunId>,
    pub group_id: String,
    pub reason: String,
    pub requested_access: Vec<String>,
    pub content_hash: String,
    pub files: Vec<NewProposalFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProposalListResponse {
    pub v: u32,
    pub space_id: SpaceId,
    pub proposals: Vec<ProposalRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProposalDecisionResponse {
    pub v: u32,
    pub proposal: ProposalRecord,
    pub applied: bool,
    pub idempotent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SteerProposalRequest {
    pub feedback: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalNotice {
    pub id: String,
    pub proposal_id: ProposalId,
    pub decision: String,
    pub feedback: Option<String>,
}
