use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize};

use crate::types::WorkflowName;

/// The name of an extension's folder in `extensions/`: lowercase letters, digits and `-`.
/// Text becomes one only through `parse`, so an id is always safe as a folder name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct ExtensionId(String);

/// The extension that holds Polvo's own events. Its folder comes with Polvo, and every space has a
/// connection for it from the start.
pub const POLVO_EXTENSION: &str = "polvo";

/// An action of an extension, such as `slack.post`. Both parts follow the rule of the id.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActionName {
    pub extension: ExtensionId,
    action: String,
}

/// An event of an extension, such as `slack.mention`. Both parts follow the rule of the id.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EventName {
    pub extension: ExtensionId,
    event: String,
}

fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl ExtensionId {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_polvo(&self) -> bool {
        self.0 == POLVO_EXTENSION
    }
}

impl TryFrom<&str> for ExtensionId {
    type Error = String;

    fn try_from(text: &str) -> Result<Self, String> {
        text.parse()
    }
}

impl<'de> Deserialize<'de> for ExtensionId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

impl FromStr for ExtensionId {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        if !is_name(text) {
            return Err(format!(
                "`{text}` is not the id of an extension: use lowercase letters, digits and -"
            ));
        }
        Ok(Self(text.to_string()))
    }
}

impl ActionName {
    /// The action `action` of `extension`.
    pub fn of(extension: &ExtensionId, action: &str) -> Result<Self, String> {
        if !is_name(action) {
            return Err(format!(
                "`{action}` is not the name of an action: use lowercase letters, digits and -"
            ));
        }
        Ok(Self {
            extension: extension.clone(),
            action: action.to_string(),
        })
    }

    /// The part after the dot, which is the action's key in the manifest.
    pub fn action(&self) -> &str {
        &self.action
    }
}

impl FromStr for ActionName {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let (extension, action) = text
            .split_once('.')
            .ok_or_else(|| format!("`{text}` is not an action: write it as `extension.action`"))?;
        Self::of(&extension.parse()?, action)
    }
}

impl fmt::Display for ExtensionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

impl Serialize for ActionName {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl fmt::Display for ActionName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.extension, self.action)
    }
}

impl EventName {
    /// The event `event` of `extension`.
    pub fn of(extension: &ExtensionId, event: &str) -> Result<Self, String> {
        if !is_name(event) {
            return Err(format!(
                "`{event}` is not the name of an event: use lowercase letters, digits and -"
            ));
        }
        Ok(Self {
            extension: extension.clone(),
            event: event.to_string(),
        })
    }

    /// The part after the dot, which is the event's key in the manifest.
    pub fn event(&self) -> &str {
        &self.event
    }
}

impl FromStr for EventName {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let (extension, event) = text
            .split_once('.')
            .ok_or_else(|| format!("`{text}` is not an event: write it as `extension.event`"))?;
        Self::of(&extension.parse()?, event)
    }
}

impl<'de> Deserialize<'de> for EventName {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

impl Serialize for EventName {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl fmt::Display for EventName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.extension, self.event)
    }
}

/// Whether a space uses an extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionState {
    NotConnected,
    /// The space saved a part, and has a webhook address. Nothing can use the extension yet.
    InSetup,
    /// The space gave its credentials, and its agents and workflows can use the actions.
    Connected,
}

/// An installed extension, as one space sees it.
#[derive(Debug, Serialize)]
pub struct ExtensionInfo {
    pub id: ExtensionId,
    /// The id, for an extension that cannot be read.
    pub title: String,
    pub state: ConnectionState,
    pub credentials: Vec<CredentialFieldInfo>,
    pub settings: Vec<SettingFieldInfo>,
    pub actions: Vec<ActionInfo>,
    /// Those of its manifest. The events of schedules are listed with the schedules.
    pub events: Vec<EventInfo>,
    /// Whether a service sends its events, so that it has an address and rules on who may start
    /// work. Else Polvo raises them itself.
    pub takes_webhooks: bool,
    /// Whether the events of the space's schedules are its events too.
    pub has_schedules: bool,
    /// Whether the owner can change and remove its connection.
    pub removable: bool,
    /// An event cannot start its workflow now. The page of the extension says which and why.
    pub events_stuck: bool,
    /// Where the service sends its events, from the first step of the setup on. For the owner
    /// only: never in a log or a prompt. None without a public address of Polvo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub webhook_url: Option<String>,
    /// When the service last checked that address and passed, with the signing secret that is
    /// saved now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub webhook_checked_at: Option<String>,
    /// When a request with a wrong signature came to that address, before any passed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub webhook_refused_at: Option<String>,
    /// How to set it up, if its files describe that.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub setup: Option<SetupInfo>,
    /// Why Polvo cannot use the setup that they describe. The extension works all the same.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub setup_error: Option<String>,
    /// Why Polvo cannot read the extension or what the space saved for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// A secret of an extension. The page learns whether the space has it, never what it is.
#[derive(Debug, Serialize)]
pub struct CredentialFieldInfo {
    pub key: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    pub set: bool,
    /// The space can connect without it: it is only for receiving events.
    pub optional: bool,
    /// How a value of it starts. The page checks it, the server does not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
}

/// The setup of an extension, for the page to draw. Every text is plain, with `**bold**` as the
/// only markup.
#[derive(Debug, Serialize)]
pub struct SetupInfo {
    /// What to do to connect. Never empty.
    pub connect: Vec<SetupPart>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer: Option<SetupAnswer>,
    /// What to try once the workflow of `answer` is on.
    pub r#try: Vec<SetupTry>,
}

#[derive(Debug, Serialize)]
pub struct SetupPart {
    pub title: String,
    pub text: String,
    /// In its place when there is no address, so that nobody can write to the extension.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_without_address: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<SetupLink>,
    /// Keys of the credentials and the settings that the part asks for.
    pub fields: Vec<String>,
    /// The part waits until the service checked the webhook address.
    pub address_check: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<SetupHelp>,
}

#[derive(Debug, Serialize)]
pub struct SetupLink {
    pub label: String,
    pub url: String,
    /// The page adds `content` to the address under this name. One is never without the other.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parameter: Option<String>,
    /// `{{webhook_address}}` in it stands for the webhook address.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// In its place when there is no address. Always there when `content` needs one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_without_address: Option<String>,
}

/// The workflow that answers what people write in the service.
#[derive(Debug, Serialize)]
pub struct SetupAnswer {
    pub workflow: WorkflowName,
    /// The extension's own file, for `workflows/<workflow>.yaml` of the space.
    pub content: String,
    pub events: Vec<EventName>,
}

#[derive(Debug, Serialize)]
pub struct SetupTry {
    pub title: String,
    pub text: String,
    pub event: EventName,
    pub until: SetupUntil,
    /// Texts for the owner to copy, in order.
    pub copy: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<SetupHelp>,
}

/// When something to try is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupUntil {
    /// The event came, and the owner put its sender on the allowlist.
    SenderAllowed,
    /// The run that the event started has ended well.
    Answered,
}

/// What to look at when a part does not go on.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupHelp {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct SettingFieldInfo {
    pub key: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    /// Empty when the space has not set it.
    pub value: String,
}

#[derive(Debug, Serialize)]
pub struct ActionInfo {
    pub name: ActionName,
    pub description: String,
}

/// An event that the extension can receive, which the owner can turn a workflow on for.
#[derive(Debug, Serialize)]
pub struct EventInfo {
    pub name: EventName,
    pub description: String,
}

/// A row of `extension_connections`.
#[derive(Debug)]
pub struct StoredExtensionConnection {
    /// A JSON object of texts.
    pub settings_json: String,
    /// A JSON object of texts, encrypted as one secret. Empty when there is nothing to encrypt.
    pub encrypted_credentials: String,
    /// False while the owner sets the extension up.
    pub connected: bool,
    /// When the service last checked the webhook address, with the signing secret of this row.
    pub webhook_checked_at: Option<String>,
    /// When a request with a wrong signature came first, with that secret and before any passed.
    pub webhook_refused_at: Option<String>,
}
