use std::fmt;
use std::str::FromStr;

/// The name of an extension's folder in `extensions/`: lowercase letters, digits and `-`.
/// Text becomes one only through `parse`, so an id is always safe as a folder name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExtensionId(String);

/// An action of an extension, such as `slack.post`. Both parts follow the rule of the id.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActionName {
    pub extension: ExtensionId,
    action: String,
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

impl fmt::Display for ActionName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.extension, self.action)
    }
}
