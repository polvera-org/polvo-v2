//! One type per kind of id, so that the compiler rejects swapped ids. In JSON, YAML and the
//! database an id is plain text. Text becomes an id once, where it enters the server.

use serde::{Deserialize, Serialize};

macro_rules! id_types {
    ($($(#[$doc:meta])* $name:ident)*) => {$(
        $(#[$doc])*
        #[derive(
            Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl<T: Into<String>> From<T> for $name {
            fn from(text: T) -> Self {
                Self(text.into())
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.pad(&self.0)
            }
        }
    )*};
}

id_types! {
    SpaceId
    ThreadId
    RunId
    /// A message of the owner that waits for its chat to be free.
    QueuedMessageId
    /// The agent's folder name in the space.
    AgentId
    ProposalId
    /// A computer that joined this hub.
    ArmId
    /// A sandbox on an arm, as the arm calls it. A name can come back; this does not.
    SandboxId
    /// The name of the task's folder in `tasks/`.
    TaskId
    /// Chosen by the caller, so that a repeated request runs once.
    RequestId
}

/// A saved webhook request. The database counts them in the order they came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReceivedEventId(pub i64);

impl AgentId {
    /// Older builds stored some agents as `<space_id>:<agent>`. Returns the `<agent>` part.
    pub fn without_space(&self, space_id: &SpaceId) -> Self {
        let prefix = format!("{space_id}:");
        self.0.strip_prefix(&prefix).unwrap_or(&self.0).into()
    }
}
