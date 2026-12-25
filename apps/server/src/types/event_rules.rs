//! What the owner decides about the events of an extension in a space: which workflow each one
//! starts, and who may start it.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::types::{AgentId, EventName, ExtensionId, WorkflowName};

/// Maximum characters of a key that a service gives.
const MAX_KEY_CHARS: usize = 256;

/// The id that a service gives to a person, such as `U0123ABC`. Not a name: people change those.
/// Text becomes one only through `parse`, by the rule for what `receive` answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct SenderId(String);

impl SenderId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for SenderId {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        bounded_key("sender", text)
            .map(Self)
            .map_err(|why| format!("this is not the id of a sender: {why}"))
    }
}

impl fmt::Display for SenderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

/// A key that a service gives, trimmed: not empty, at most 256 characters, and without a hidden
/// one, so that two keys that look the same on a page are the same. Fails with what is wrong
/// with `field`.
pub fn bounded_key(field: &str, value: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err(format!("an empty `{field}`"));
    }
    if value.chars().count() > MAX_KEY_CHARS {
        return Err(format!("`{field}` longer than {MAX_KEY_CHARS} characters"));
    }
    if value.chars().any(is_hidden) {
        return Err(format!("control or invisible characters in `{field}`"));
    }
    Ok(value.to_string())
}

/// A stranger's text as one line in which nothing is hidden: every hidden character is a space,
/// and spaces that follow each other are one.
pub fn one_line(text: &str) -> String {
    let shown: String = text
        .chars()
        .map(|c| if is_hidden(c) { ' ' } else { c })
        .collect();
    shown.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A character that a page or a terminal does not show as itself: a control character (NUL, the
/// start of an escape code, a new line), or one that takes no room or turns the direction of the
/// text (zero-width characters, the right-to-left override, tags). These are Unicode's format
/// characters (Cf), its line and paragraph separators, and all that it says to draw as nothing
/// (Default_Ignorable_Code_Point). An emoji can hold one: a variation selector or a joiner.
pub fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{00AD}'
                | '\u{034F}'
                | '\u{0600}'..='\u{0605}'
                | '\u{061C}'
                | '\u{06DD}'
                | '\u{070F}'
                | '\u{0890}'..='\u{0891}'
                | '\u{08E2}'
                | '\u{115F}'..='\u{1160}'
                | '\u{17B4}'..='\u{17B5}'
                | '\u{180B}'..='\u{180F}'
                | '\u{200B}'..='\u{200F}'
                | '\u{2028}'..='\u{202E}'
                | '\u{2060}'..='\u{206F}'
                | '\u{3164}'
                | '\u{FE00}'..='\u{FE0F}'
                | '\u{FEFF}'
                | '\u{FFA0}'
                | '\u{FFF0}'..='\u{FFFB}'
                | '\u{110BD}'
                | '\u{110CD}'
                | '\u{13430}'..='\u{1343F}'
                | '\u{1BCA0}'..='\u{1BCA3}'
                | '\u{1D173}'..='\u{1D17A}'
                | '\u{E0000}'..='\u{E0FFF}'
        )
}

/// A workflow that the owner turned on for an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventSubscription {
    pub event: EventName,
    pub workflow: WorkflowName,
    /// Whose chat the event goes to.
    pub agent_id: AgentId,
    /// The SHA-256 of the exact bytes of the file that the owner approved.
    pub approved_sha256: String,
}

/// What is saved about the events of a connected extension.
#[derive(Debug, Serialize)]
pub struct EventRules {
    #[serde(skip)]
    pub subscriptions: Vec<EventSubscription>,
    /// Whether an event that is not `restricted` starts work whoever sent it.
    pub open_to_everyone: bool,
    /// Allowed senders by id, then refused ones, the last one first.
    pub senders: Vec<SenderInfo>,
    pub last_event_at: Option<String>,
    /// Why an event failed, until another one starts a run.
    pub last_error: Option<String>,
    /// Why the oldest event that Polvo could not go on with still waits. It is tried again.
    pub waiting_error: Option<String>,
    /// Set while events are paused, because too many started work within an hour.
    pub paused_until: Option<String>,
}

/// Someone whom the owner allowed, or who was refused.
#[derive(Debug, Serialize)]
pub struct SenderInfo {
    pub id: SenderId,
    pub allowed: bool,
    /// The last event of this sender that was refused.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refused: Option<RefusedEvent>,
}

#[derive(Debug, Serialize)]
pub struct RefusedEvent {
    pub event: EventName,
    /// The start of what a stranger wrote, as [`one_line`].
    pub preview: String,
    pub at: String,
}

/// Whether an event starts its workflow now, or waits for the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SubscriptionState {
    /// The file is the one that the owner approved, and it can run.
    Approved,
    /// The file is not the one that the owner approved, or an agent made one of its agents anew.
    Changed,
    /// It cannot run, or it holds what the owner could not see.
    Unusable,
}

#[derive(Debug, Serialize)]
pub struct SubscriptionInfo {
    pub event: EventName,
    pub workflow: WorkflowName,
    pub agent_id: AgentId,
    pub state: SubscriptionState,
    /// Why it is unusable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// It cannot start now, and the oldest event that is not done has not started it yet.
    pub event_waits: bool,
}

/// Answer of `GET …/extensions/{extension_id}/events`, and of every change under it.
#[derive(Debug, Serialize)]
pub struct ExtensionEventsResponse {
    pub v: u32,
    pub subscriptions: Vec<SubscriptionInfo>,
    /// Where the service sends its events. For the owner only: never in a log or a prompt. None
    /// when Polvo has no public address, and for Polvo's own events, which no service sends.
    pub webhook_url: Option<String>,
    #[serde(flatten)]
    pub rules: EventRules,
}

/// What the owner reads before a workflow is turned on for an event: the file as it is now, and
/// what it can reach. What every agent reaches is the same each time, so it is not a field: the
/// wiki, the tasks and the workflows of the space, its own files, the home folder that all agents
/// of the space share (with every tool and login that one of them left there), and the login of
/// the model account it runs on.
#[derive(Debug, Serialize)]
pub struct WorkflowReview {
    pub v: u32,
    pub text: String,
    /// Of the exact bytes of the file. The owner approves by sending it back.
    pub sha256: String,
    /// Whether the sandboxes of the space reach the network.
    pub network: bool,
    /// Where the Git of every agent is signed in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git_host: Option<String>,
    /// The connected extensions, whose actions every agent may use.
    pub extensions: Vec<ExtensionId>,
    /// The agent of the chat first, then every other agent that a step names.
    pub agents: Vec<AgentReach>,
}

/// What `agent.yaml` gives to one agent.
#[derive(Debug, Serialize)]
pub struct AgentReach {
    pub id: AgentId,
    pub name: String,
    pub projects: Vec<String>,
    pub credentials: Vec<String>,
    pub skills: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApproveWorkflowRequest {
    pub agent_id: AgentId,
    /// The `sha256` of the review that the owner read.
    pub sha256: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenToEveryoneRequest {
    pub open_to_everyone: bool,
}
