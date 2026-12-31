use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::types::owner::one_line_name;
use crate::types::{ArmId, ArmState, ArmUpdateState, SandboxId, SpaceId};

/// What an arm is called: one trimmed line of 1 to 80 characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArmName(String);

impl ArmName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ArmName {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let name = one_line_name(&text)?;
        if name.is_empty() {
            return Err("An arm needs a name.".to_string());
        }
        Ok(Self(name))
    }
}

/// What a workbench is called: a label of a host name, so that `ssh` can name it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct WorkbenchName(String);

impl FromStr for WorkbenchName {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let fits = |byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-');
        let dash_at_an_end = text.starts_with('-') || text.ends_with('-');
        if !(1..=63).contains(&text.len()) || !text.bytes().all(fits) || dash_at_an_end {
            return Err(
                "The name of a workbench has 1 to 63 lowercase letters, digits and dashes, and \
                 no dash at its start or end."
                    .to_string(),
            );
        }
        Ok(Self(text.to_string()))
    }
}

impl TryFrom<String> for WorkbenchName {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl fmt::Display for WorkbenchName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A computer that joined the hub.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Arm {
    pub id: ArmId,
    pub name: String,
    pub state: ArmState,
    pub joined_at: String,
    /// The last time the hub heard from it. Nothing: it never connected.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_seen_at: Option<String>,
    /// There when the state is `needs_update`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update: Option<ArmUpdate>,
    /// Whether it can run workbenches, as it said when it connected. Only an online arm has it, and
    /// not one that said nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workbenches: Option<ArmWorkbenches>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArmWorkbenches {
    Ready,
    /// The arm's sentence for why it cannot.
    Missing(String),
}

/// The two versions that do not fit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmUpdate {
    /// Nothing: the arm is older than this and names none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arm_version: Option<String>,
    pub hub_version: String,
    /// Nothing: the arm cannot update itself to the hub's version.
    #[serde(flatten)]
    pub step: Option<ArmUpdateStep>,
}

/// How far the update of an arm is that the owner asks for on the hub.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmUpdateStep {
    pub state: ArmUpdateState,
    /// The arm's sentence for why it failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl From<ArmUpdateState> for ArmUpdateStep {
    fn from(state: ArmUpdateState) -> Self {
        Self {
            state,
            message: None,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ArmsResponse {
    pub v: u32,
    pub arms: Vec<Arm>,
    /// The hub's `--public-url`. Without it the page knows only the address it is open at.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub public_url: Option<String>,
}

/// A workbench as the owner sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workbench {
    /// Tells it from another that had or gets its name.
    pub id: SandboxId,
    pub name: WorkbenchName,
    pub space_id: SpaceId,
    pub space_name: String,
    /// The name of the agent. Nothing: the space has no agent with that id any more.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opened_by: Option<String>,
    pub opened_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct WorkbenchesResponse {
    pub v: u32,
    pub workbenches: Vec<Workbench>,
}

// The bodies below hold a secret, so they have no `Debug`: no log can print one.

#[derive(Serialize, Deserialize)]
pub struct ArmCodeResponse {
    pub v: u32,
    pub code: String,
    pub expires_at: String,
}

#[derive(Serialize, Deserialize)]
pub struct JoinRequest {
    pub code: String,
    pub name: String,
}

#[derive(Serialize, Deserialize)]
pub struct JoinResponse {
    pub v: u32,
    pub token: String,
}
