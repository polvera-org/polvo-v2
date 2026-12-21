use std::path::Path;

use anyhow::Result;
use sandcrab_sdk::MountMode;

use super::{GUEST_CLAUDE, payload_root};
use crate::sandbox::SandboxEnvironment;

/// Add the programs, the login and the variables of a harness to a sandbox.
pub fn add_harness(data_dir: &Path, harness: &str, env: &mut SandboxEnvironment) -> Result<()> {
    env.mount(payload_root(data_dir), "/opt/polvo", MountMode::ReadOnly);
    let auth = data_dir.join("oauth").join(harness);
    std::fs::create_dir_all(&auth)?;
    env.mount(auth, format!("/auth/{harness}"), MountMode::ReadWrite);
    env.set("DISABLE_AUTOUPDATER", "1");
    env.set("DISABLE_UPDATES", "1");
    if harness == "claude" {
        env.set("CLAUDE_CONFIG_DIR", "/auth/claude");
        env.set("CLAUDE_CODE_EXECUTABLE", GUEST_CLAUDE);
        env.set("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1");
        env.set("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS", "1");
    }
    if harness == "antigravity" {
        env.set("AGY_CLI_DISABLE_AUTO_UPDATE", "true");
    }
    Ok(())
}
