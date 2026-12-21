//! Sandboxes, for the turns of agents and for Polvo's own jobs.

mod environment;
mod job;
mod sandcrab;

pub(crate) use environment::IMAGE_PATH;
pub use environment::{MountEntry, SandboxEnvironment};
pub(crate) use job::{JobSandbox, Program, run_job};
pub(crate) use sandcrab::Backend;
pub use sandcrab::{SandcrabInstall, SpaceSandboxSpawner};

/// The Sandcrab template of every sandbox. `append_computer` tells agents what is in it.
pub const SANDBOX_TEMPLATE: &str = "general";
