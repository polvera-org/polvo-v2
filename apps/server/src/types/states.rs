//! States with a fixed set of names. Each name is the text used in JSON and in the database.

use std::str::FromStr;

use serde::{Deserialize, Serialize};

macro_rules! state_types {
    ($($(#[$doc:meta])* $name:ident {
        $($(#[$about:meta])* $variant:ident = $text:literal)*
    })*) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        pub enum $name {
            $($(#[$about])* #[serde(rename = $text)] $variant,)*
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
                text.parse()
            }
        }

        impl FromStr for $name {
            type Err = String;

            fn from_str(text: &str) -> Result<Self, String> {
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
    /// it gives, or the result of a step it was given. An `outside` message comes from a person
    /// outside Polvo, through an extension: it is never an order from the owner.
    MessageRole {
        User = "user"
        Assistant = "assistant"
        Teammate = "teammate"
        Outside = "outside"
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
    /// Where the cost of a model's answer comes from. `unknown` has no cost.
    CostProvenance {
        Reported = "reported"
        Estimated = "estimated"
        Unknown = "unknown"
    }
    /// How far the work on a saved webhook request is.
    ReceivedEventState {
        Received = "received"
        Accepted = "accepted"
        Done = "done"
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
    /// Whether an arm can work for the hub now.
    ArmState {
        Offline = "offline"
        Online = "online"
        NeedsUpdate = "needs_update"
    }
    /// How far the update of an arm from the hub is.
    ArmUpdateState {
        /// The owner can ask for it.
        Ready = "ready"
        Asked = "asked"
        WaitingForPackage = "waiting_for_package"
        Installing = "installing"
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
