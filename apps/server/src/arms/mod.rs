//! The owner's other computers, the arms of this hub. The hub's side is `codes`, for joining, and
//! `connected`, for the open connections. What `polvo arm` does on the other computer is `join`,
//! `sandcrab`, which starts Sandcrab's server there, and then `connect`; `update` puts a newer Polvo
//! in its place; `git_credential` gives the token to the computer's own Git.
//!
//! A stream carries bytes between the hub and that server. The hub asks for one (`streams`), the
//! arm dials it (`dialled`), and each side joins its end to a local socket (`relay`). `workbenches`
//! are the sandboxes that the agents of a space open there by name, and `ssh` carries an agent's
//! `ssh` into one, with the keys of `ssh_folder`.

mod codes;
mod connect;
mod connected;
mod dialled;
mod git_credential;
mod join;
mod relay;
mod sandcrab;
mod ssh;
mod ssh_folder;
mod streams;
mod update;
mod workbenches;

use std::time::Duration;

pub use codes::{CODE_MINUTES, CodeRefusal, JoinCodes};
pub use connected::{ConnectedArms, Goodbye};
pub use git_credential::answer_git;
pub use join::{ArmEnd, run_arm, run_arm_as};
pub(crate) use relay::MAX_CHUNK;
pub use ssh_folder::SSH_PORT;
pub use streams::{ArmStream, StreamId};
pub use workbenches::{Opened, Removal, WorkbenchId};

/// The version of this Polvo, as a hub and as an arm.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The header in which an arm names its version when it connects.
pub const VERSION_HEADER: &str = "x-polvo-version";
/// The header in which an arm names the stream that it opens. Not in the address, which logs keep.
pub const STREAM_HEADER: &str = "x-polvo-stream";
/// The header in which an arm says, when it connects, whether a workbench can be opened there.
pub const WORKBENCHES_HEADER: &str = "x-polvo-workbenches";
/// What it holds when one can. Anything else is the sentence that says why not.
const WORKBENCHES_READY: &str = "ready";
/// The hub's error code for an arm whose version it does not take.
pub const NEEDS_UPDATE: &str = "arm_needs_update";
/// The header about an update of the arm. The arm says in it how far it is, each time it connects. An
/// arm that cannot do it has no such header. The hub answers with its own version in it when the
/// owner wants the arm to have that.
pub const UPDATE_HEADER: &str = "x-polvo-update";
/// How often an arm sends a ping, which the hub answers.
const PING_EVERY: Duration = Duration::from_secs(15);
/// After this long without a word, each side takes the other for gone.
const SILENCE: Duration = Duration::from_secs(30);
/// How long the other side has to read the last of a connection before it is gone.
const GOODBYE_WAIT: Duration = Duration::from_secs(5);
/// The processes that Sandcrab runs in one sandbox at once. Each SSH connection is one.
const MAX_PROCESSES: usize = 64;
/// The streams that the hub keeps open to one arm at once: every SSH connection that its sandboxes
/// can have, and room for other calls beside them.
const MAX_STREAMS: usize = (sandcrab::MAX_SANDBOXES as usize + 1) * MAX_PROCESSES;
/// The close codes of the hub for an arm that must not connect again.
const REMOVED: u16 = 4001;
const REPLACED: u16 = 4002;
/// The exit code of `polvo arm` when it stopped for good, so that a service does not start it
/// again. It is `EX_CONFIG` of `sysexits.h`.
pub const STOPPED_EXIT_CODE: i32 = 78;
/// The exit code of `polvo arm` when its service must start it again, with the program that is in
/// its place now. It is `EX_TEMPFAIL`: to the service it is a failure like any other.
pub const START_AGAIN_EXIT_CODE: i32 = 75;
