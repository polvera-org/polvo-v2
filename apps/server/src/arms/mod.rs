//! The owner's other computers, the arms of this hub. `codes` is the hub's side of joining, `join`
//! is what `polvo arm` does on the other computer.

mod codes;
mod join;

pub use codes::{CODE_MINUTES, CodeRefusal, JoinCodes};
pub use join::run_arm;
