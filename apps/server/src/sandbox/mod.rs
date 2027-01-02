//! Sandboxes, for the turns of agents and for Polvo's own jobs.

mod environment;
mod job;
mod sandcrab;
mod why_it_ended;

pub(crate) use environment::IMAGE_PATH;
pub use environment::{AnsweredPort, MountEntry, SandboxEnvironment};
pub(crate) use job::{JobSandbox, Program, run_job};
pub(crate) use sandcrab::NO_CRABD;
pub use sandcrab::{SandcrabInstall, SpaceSandboxSpawner};

/// The Sandcrab template of every sandbox. `append_computer` tells agents what is in it.
pub const SANDBOX_TEMPLATE: &str = "general";
