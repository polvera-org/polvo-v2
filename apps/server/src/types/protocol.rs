use crate::types::{
    AgentId, ExtensionId, MessageRole, QueuedMessageId, RequestId, RunId, RunOutcome, RunState,
    SpaceId, ThreadId,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub const API_VERSION: u32 = 1;
pub const PRINCIPAL_OWNER: &str = "owner";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RetryPolicy {
    Safe,
    AfterChange,
    Never,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApiErrorBody {
    pub code: String,
    pub message: String,
    pub retry: RetryPolicy,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repair: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
    /// The chat to go to, such as the one where a workflow is stopped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<ThreadId>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApiErrorEnvelope {
    pub v: u32,
    pub error: ApiErrorBody,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PrereqStatus {
    Ok,
    Missing,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Prerequisite {
    pub status: PrereqStatus,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HealthPrerequisites {
    pub docker: Prerequisite,
    pub template: Prerequisite,
    pub crabd: Prerequisite,
    pub provider_key: Prerequisite,
    pub data_dir: Prerequisite,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HealthResponse {
    pub v: u32,
    pub version: String,
    #[serde(default)]
    pub runtime_mode: String,
    pub prerequisites: HealthPrerequisites,
}

/// Answer of `GET /api/v1/auth`, which needs no login.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuthStatus {
    pub v: u32,
    pub password_set: bool,
}

/// The first sign-in: the pairing code that the server printed, and a new password.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SetupRequest {
    pub code: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignInRequest {
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentInfo {
    pub id: AgentId,
    pub space_id: SpaceId,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThreadInfo {
    pub id: ThreadId,
    pub space_id: SpaceId,
    pub agent_id: AgentId,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_session_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    /// A teammate started this chat with a task: its first message is not the owner's.
    #[serde(default)]
    pub delegated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpaceInfo {
    pub id: SpaceId,
    pub name: String,
    pub agents: Vec<AgentInfo>,
    pub threads: Vec<ThreadInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpacesResponse {
    pub v: u32,
    pub spaces: Vec<SpaceInfo>,
}

/// Where a message from outside Polvo came from.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OutsideSource {
    /// The extension that received it.
    pub service: ExtensionId,
    /// The sender's id in that service, as the extension's `receive` gave it.
    pub sender: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MessageRecord {
    pub id: String,
    pub space_id: SpaceId,
    pub thread_id: ThreadId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
    pub role: MessageRole,
    /// The teammate's chat that a `teammate` message came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_thread_id: Option<ThreadId>,
    /// How the teammate's turn ended whose result a `teammate` message brings. `None` for a task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_outcome: Option<RunOutcome>,
    /// Where an `outside` message came from. Also on the task of a workflow step whose run an
    /// event started: it holds that event's text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<OutsideSource>,
    pub text: String,
    pub status: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RunError {
    pub code: String,
    pub message: String,
}

/// Ends the error of a turn in which an action ran, or may have. Whoever tries a failed turn
/// again by itself looks for it first: the action may already have had its effect.
pub const NOT_TRIED_AGAIN: &str =
    "so Polvo does not try the turn again by itself. Check what the action did before you do.";

impl RunError {
    /// The error of a turn that did not succeed and in which the program of an action started.
    pub fn after_an_action(error: Option<Self>) -> Self {
        let why = format!(
            "An action ran in this turn and may already have had its effect, {NOT_TRIED_AGAIN}"
        );
        match error {
            Some(Self { code, message }) => Self {
                code,
                message: format!("{message}\n\n{why}"),
            },
            None => Self {
                code: "action_ran".to_string(),
                message: why,
            },
        }
    }

    /// Whether the agent was stopped for how long it worked, or for going in circles. Another try
    /// or another model would do the same again, and the work so far is in the session.
    pub fn is_own_stop(&self) -> bool {
        matches!(
            self.code.as_str(),
            "max_turns" | "budget_exceeded" | "loop_detected"
        )
    }

    /// Whether the turn ended before the agent got its message, as when the sandbox did not start.
    /// A later turn then brings that message. Never one that the model or its provider answered:
    /// the message may be why the turn failed, and would make every later one fail too.
    pub fn is_before_the_message(&self) -> bool {
        matches!(
            self.code.as_str(),
            "invalid_space"
                | "network_off"
                | "antigravity_not_supported"
                | "sandbox_unavailable"
                | "session_open_failed"
                | "engine_stopped"
        ) && !self.message.contains(NOT_TRIED_AGAIN)
    }

    /// Whether the account or the model had no room left.
    pub fn is_limit(&self) -> bool {
        let text = format!("{} {}", self.code, self.message).to_ascii_lowercase();
        [
            "quota",
            "rate limit",
            "rate_limit",
            "429",
            "insufficient",
            "usage_limit",
            "limit exceeded",
            "credit",
        ]
        .iter()
        .any(|needle| text.contains(needle))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RunRecord {
    pub id: RunId,
    pub space_id: SpaceId,
    pub thread_id: ThreadId,
    pub agent_id: AgentId,
    pub user_message_id: String,
    pub status: RunState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<RunOutcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RunError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<u64>,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<String>,
    /// Set in a thread snapshot when another chat or a workflow waits for what this turn says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<GivenTask>,
}

/// The task of a turn that another chat gave: stopping the turn takes its result from that chat.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GivenTask {
    /// The chat that delegated it, or that started the workflow.
    pub from_thread_id: ThreadId,
    pub workflow_step: bool,
}

/// A picture that a tool call returned to the agent. `name` is the file that Polvo keeps for the chat.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolImage {
    pub name: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolRecord {
    pub tool_call_id: String,
    pub run_id: RunId,
    pub name: String,
    /// What the agent asked for. Long texts are cut.
    pub input: Value,
    /// What came back, as text to read. A failed call has the error.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_error: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ToolImage>,
    pub started_at: String,
    /// Absent while it runs, and for a call that never ended because its run stopped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<String>,
}

/// What Polvo did with one thing an agent changed in its own files during a turn.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentFileItem {
    pub kind: String,
    pub action: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileSyncRecord {
    #[serde(default)]
    pub run_id: RunId,
    pub agent_id: AgentId,
    pub items: Vec<AgentFileItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThreadSnapshot {
    pub v: u32,
    pub space_id: SpaceId,
    pub cursor: i64,
    pub thread: ThreadInfo,
    pub messages: Vec<MessageRecord>,
    /// The thread has messages before these.
    #[serde(default)]
    pub has_older: bool,
    /// The thread holds text from outside Polvo, in these messages or in others.
    #[serde(default)]
    pub outside: bool,
    pub runs: Vec<RunRecord>,
    pub tools: Vec<ToolRecord>,
    #[serde(default)]
    pub file_syncs: Vec<FileSyncRecord>,
    /// What the owner sent while the agent worked, oldest first. It is sent when the chat is free.
    #[serde(default)]
    pub queued: Vec<QueuedMessage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_summary: Option<ContextSummary>,
}

/// A message of the owner that waits for its chat to be free.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QueuedMessage {
    pub id: QueuedMessageId,
    pub text: String,
    pub created_at: String,
    /// The running turn is asked to take it now, so it cannot be taken out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub offered: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextSummary {
    pub agent_name: String,
    pub model: String,
    pub harness: String,
    pub soul_loaded: bool,
    pub memory_notes: usize,
    pub skills: Vec<String>,
    pub projects: Vec<String>,
    pub wiki_notes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum CommandRequest {
    Send {
        v: u32,
        space_id: SpaceId,
        thread_id: ThreadId,
        request_id: RequestId,
        text: String,
    },
    Cancel {
        v: u32,
        space_id: SpaceId,
        run_id: RunId,
        request_id: RequestId,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SendAck {
    pub v: u32,
    pub space_id: SpaceId,
    pub request_id: RequestId,
    pub message_id: String,
    pub run_id: RunId,
}

/// The answer to a `send` for a busy chat: the message waits, and no run was started for it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QueuedAck {
    pub v: u32,
    pub space_id: SpaceId,
    pub request_id: RequestId,
    pub queued: QueuedMessage,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CancelAck {
    pub v: u32,
    pub space_id: SpaceId,
    pub request_id: RequestId,
    pub run_id: RunId,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EventEnvelope {
    pub v: u32,
    pub space_id: SpaceId,
    pub cursor: i64,
    pub thread_id: ThreadId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
    pub kind: String,
    pub created_at: String,
    pub data: Value,
}

impl EventEnvelope {
    /// Says that something in a space changed. It is not saved and has no data: pages load again.
    pub fn change(space_id: &SpaceId, kind: &str) -> Self {
        Self {
            v: API_VERSION,
            space_id: space_id.clone(),
            cursor: 0,
            thread_id: ThreadId::default(),
            run_id: None,
            kind: kind.to_string(),
            created_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            data: Value::Null,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_quota_and_rate_limit_errors() {
        assert!(
            RunError {
                code: "provider".into(),
                message: "subscription_sharing_usage_limit_exceeded".into(),
            }
            .is_limit()
        );
        assert!(
            !RunError {
                code: "acp_unavailable".into(),
                message: "guest process closed".into(),
            }
            .is_limit()
        );
    }
}
