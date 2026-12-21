mod container;
mod install;
mod paths;

pub use container::Container;
pub use install::{ensure_gh, ensure_guest_payloads};
pub use paths::{
    GUEST_ACP_ADAPTER, GUEST_AGY, GUEST_CLAUDE, GUEST_NODE, GUEST_TOOLS, SANDBOX_TEMPLATE, gh_dir,
    guest_image, linux_arch, payload_ready, payload_root, tools_root,
};
