//! Why a save of a shared agent did not reach every space.

use crate::storage::Storage;
use crate::types::SpaceId;

#[derive(Debug)]
pub enum ProfileError {
    MainProtected(String),
    Diverged(String),
    /// The first space is saved, and another one cannot take the change now.
    Busy(String),
    Invalid(String),
}

impl ProfileError {
    fn message(&mut self) -> &mut String {
        match self {
            Self::MainProtected(msg)
            | Self::Diverged(msg)
            | Self::Busy(msg)
            | Self::Invalid(msg) => msg,
        }
    }
}

impl std::fmt::Display for ProfileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MainProtected(msg)
            | Self::Diverged(msg)
            | Self::Busy(msg)
            | Self::Invalid(msg) => write!(f, "{msg}"),
        }
    }
}

/// The spaces that did not take a save. Each is named once, with what failed there first.
#[derive(Default)]
pub struct SpaceFailures(Vec<(SpaceId, ProfileError)>);

impl SpaceFailures {
    /// `what` says what did not happen, with the name of the space.
    pub(super) fn add(
        &mut self,
        storage: &Storage,
        space_id: &SpaceId,
        what: impl FnOnce(&str) -> String,
        mut why: ProfileError,
    ) {
        if self.0.iter().any(|(id, _)| id == space_id) {
            return;
        }
        let name = match storage.get_space(space_id) {
            Ok(Some(space)) => space.name,
            _ => space_id.to_string(),
        };
        let msg = why.message();
        let end = if msg.ends_with('.') { "" } else { "." };
        *msg = format!("{}: {msg}{end}", what(&name));
        self.0.push((space_id.clone(), why));
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// One error that names every space, of the kind of the first. It says once to save again, when
    /// a space is only busy.
    pub fn into_result(self) -> Result<(), ProfileError> {
        let busy = |(_, error): &(SpaceId, ProfileError)| matches!(error, ProfileError::Busy(_));
        let again = self.0.iter().any(busy);
        let mut errors = self.0.into_iter().map(|(_, error)| error);
        let Some(mut first) = errors.next() else {
            return Ok(());
        };
        let msg = first.message();
        *msg = format!("Saved here. {msg}");
        for mut next in errors {
            msg.push(' ');
            msg.push_str(next.message());
        }
        if again {
            msg.push_str(" Save again later.");
        }
        Err(first)
    }
}
