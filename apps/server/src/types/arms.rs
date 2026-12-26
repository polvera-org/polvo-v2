use serde::{Deserialize, Serialize};

use crate::types::owner::one_line_name;
use crate::types::{ArmId, ArmState};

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
}

/// The two versions that do not fit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmUpdate {
    /// Nothing: the arm is older than this and names none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arm_version: Option<String>,
    pub hub_version: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ArmsResponse {
    pub v: u32,
    pub arms: Vec<Arm>,
    /// The hub's `--public-url`. Without it the page knows only the address it is open at.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub public_url: Option<String>,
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
