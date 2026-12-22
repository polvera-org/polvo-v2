//! States with a fixed set of names. Each name is the text used in JSON and in the database.

use serde::{Deserialize, Serialize};

macro_rules! state_types {
    ($($(#[$doc:meta])* $name:ident { $($variant:ident = $text:literal)* })*) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        pub enum $name {
            $(#[serde(rename = $text)] $variant,)*
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)*
                }
            }
        }

        impl TryFrom<&str> for $name {
            type Error = String;

            fn try_from(text: &str) -> Result<Self, String> {
                match text {
                    $($text => Ok(Self::$variant),)*
                    _ => Err(format!("unknown state `{text}`")),
                }
            }
        }
    )*};
}

state_types! {
    /// Who wrote a message of a chat. A `teammate` message comes from another agent's chat: a task
    /// it gives, or the result of a step it was given.
    MessageRole {
        User = "user"
        Assistant = "assistant"
        Teammate = "teammate"
    }
    /// A finished run has the state named like its [`RunOutcome`].
    RunState {
        Queued = "queued"
        Running = "running"
        Succeeded = "succeeded"
        Failed = "failed"
        Cancelled = "cancelled"
        Interrupted = "interrupted"
        SandboxLost = "sandbox_lost"
    }
    RunOutcome {
        Succeeded = "succeeded"
        Failed = "failed"
        Cancelled = "cancelled"
        Interrupted = "interrupted"
        SandboxLost = "sandbox_lost"
    }
    PlanState {
        Running = "running"
        Succeeded = "succeeded"
        Failed = "failed"
        Cancelled = "cancelled"
    }
    /// One step of a plan.
    NodeState {
        Blocked = "blocked"
        Ready = "ready"
        Running = "running"
        Succeeded = "succeeded"
        Failed = "failed"
        Cancelled = "cancelled"
    }
    /// One try at a step of a plan.
    AttemptState {
        Claimed = "claimed"
        Running = "running"
        Succeeded = "succeeded"
        Failed = "failed"
        Cancelled = "cancelled"
        Interrupted = "interrupted"
    }
    /// Which search answered a wiki search.
    WikiSearchBackend {
        Qmd = "qmd"
        SqliteFts = "sqlite_fts"
    }
    /// The state of qmd, the semantic wiki search, for Polvo or for one space.
    WikiSearchState {
        NotInstalled = "not_installed"
        Installing = "installing"
        Starting = "starting"
        Ready = "ready"
        Failed = "failed"
    }
    ProposalState {
        Pending = "pending"
        Applied = "applied"
        Rejected = "rejected"
        Steered = "steered"
        Superseded = "superseded"
    }
    TaskStatus {
        Todo = "todo"
        Doing = "doing"
        Done = "done"
    }
    /// The status of a task in the record of its changes.
    NotedTaskStatus {
        Todo = "todo"
        Doing = "doing"
        Done = "done"
        Deleted = "deleted"
    }
    /// A language of the app.
    Language {
        EnUs = "en-US"
        PtBr = "pt-BR"
    }
}

impl Language {
    /// The name that an agent is told.
    pub fn english_name(self) -> &'static str {
        match self {
            Self::EnUs => "English",
            Self::PtBr => "Brazilian Portuguese",
        }
    }
}

impl From<TaskStatus> for NotedTaskStatus {
    fn from(status: TaskStatus) -> Self {
        match status {
            TaskStatus::Todo => Self::Todo,
            TaskStatus::Doing => Self::Doing,
            TaskStatus::Done => Self::Done,
        }
    }
}

impl AttemptState {
    pub fn is_finished(self) -> bool {
        !matches!(self, Self::Claimed | Self::Running)
    }
}
