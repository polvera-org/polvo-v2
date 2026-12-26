use serde::{Deserialize, Serialize};

use crate::types::Language;

/// What the owner is called: one trimmed line of at most 80 characters. It may be empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct OwnerName(String);

impl OwnerName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for OwnerName {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        one_line_name(&text).map(Self)
    }
}

/// Trims a name and checks that it is one line of at most 80 characters.
pub(super) fn one_line_name(text: &str) -> Result<String, &'static str> {
    let name = text.trim();
    if name.chars().count() > 80 {
        return Err("A name has at most 80 characters.");
    }
    // The line and paragraph separators break a line too, but are not control characters.
    if name.contains(|c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')) {
        return Err("A name is one line, without control characters.");
    }
    Ok(name.to_string())
}

/// What Polvo knows about its owner.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnerProfile {
    pub name: OwnerName,
    /// `None` is the language of the browser.
    pub language: Option<Language>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct OwnerProfileResponse {
    pub v: u32,
    #[serde(flatten)]
    pub profile: OwnerProfile,
}

/// Replaces the whole profile.
#[derive(Debug, Deserialize)]
pub struct SaveOwnerProfileRequest {
    pub name: String,
    pub language: Option<Language>,
}
