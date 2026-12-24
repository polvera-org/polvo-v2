use serde::{Deserialize, Serialize};

use crate::types::{CostProvenance, MessageRecord, RunRecord, SpaceId, ToolRecord};

/// Answer of `GET …/runs/{run_id}/trace`: what is stored about one turn. Its messages and tool
/// calls are those of a thread snapshot.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RunTrace {
    pub v: u32,
    pub space_id: SpaceId,
    pub turn: RunRecord,
    /// What was asked and what the agent said, oldest first.
    pub messages: Vec<TraceMessage>,
    /// In the order they started.
    pub tools: Vec<TraceToolCall>,
    /// The oldest first. One for each answer of a model, or one for a whole turn, as the harness
    /// reports it.
    pub usage: Vec<TraceUsage>,
    /// What the whole turn used, with the usage that is left out. Missing if none is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub used: Option<TraceUsed>,
    /// The turns that this one gave to teammates, oldest first. Each has a trace of its own.
    pub teammate_turns: Vec<TraceTeammateTurn>,
    /// How many earlier entries of each list are not in the answer, which has a bound.
    pub left_out: TraceLeftOut,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TraceMessage {
    #[serde(flatten)]
    pub message: MessageRecord,
    /// The answer was too big to hold all of the text.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TraceToolCall {
    #[serde(flatten)]
    pub call: ToolRecord,
    /// The answer was too big to hold all of the input, which is then `null`, or of the output.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
}

/// One usage record. It has one time: when the answer had ended.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TraceUsage {
    pub model: String,
    pub provider: String,
    pub account_alias: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_nanousd: Option<i64>,
    pub cost_provenance: CostProvenance,
    pub at: String,
}

/// The sum of all usage records of a turn.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TraceUsed {
    /// Each model once, in the order they were first used.
    pub models: Vec<String>,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    /// The sum of the costs that are known. Missing if none is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_nanousd: Option<i64>,
    /// Some of the cost is estimated, not reported by the provider.
    pub estimated: bool,
    /// How many records have no cost.
    pub without_cost: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TraceTeammateTurn {
    /// The title of the teammate's chat.
    pub title: String,
    #[serde(flatten)]
    pub turn: RunRecord,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TraceLeftOut {
    pub messages: u64,
    pub tools: u64,
    pub usage: u64,
    pub teammate_turns: u64,
}
