//! The owner's other computers, the arms of this hub. The hub's side is `codes`, for joining, and
//! `connected`, for the open connections. What `polvo arm` does on the other computer is `join`
//! and then `connect`.

mod codes;
mod connect;
mod connected;
mod join;

use std::time::Duration;

pub use codes::{CODE_MINUTES, CodeRefusal, JoinCodes};
pub use connected::{ConnectedArms, Goodbye};
pub use join::run_arm;

/// How often an arm sends a ping, which the hub answers.
const PING_EVERY: Duration = Duration::from_secs(15);
/// After this long without a word, each side takes the other for gone.
const SILENCE: Duration = Duration::from_secs(30);
/// The close codes of the hub for an arm that must not connect again.
const REMOVED: u16 = 4001;
const REPLACED: u16 = 4002;
/// The exit code of `polvo arm` when it stopped for good, so that a service does not start it
/// again. It is `EX_CONFIG` of `sysexits.h`.
pub const STOPPED_EXIT_CODE: i32 = 78;
