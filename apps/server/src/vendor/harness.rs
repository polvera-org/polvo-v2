use std::io::{ErrorKind, Write};
use std::path::Path;

use anyhow::Result;
use sandcrab_sdk::MountMode;

use super::{GUEST_CLAUDE, payload_root};
use crate::sandbox::SandboxEnvironment;

/// Add the programs, the login and the variables of a harness to a sandbox.
pub fn add_harness(data_dir: &Path, harness: &str, env: &mut SandboxEnvironment) -> Result<()> {
    let folder = data_dir.join("oauth").join(harness);
    add_harness_in(data_dir, harness, &folder, env)
}

/// The same with another folder for what the harness keeps, so without the login.
pub fn add_harness_in(
    data_dir: &Path,
    harness: &str,
    folder: &Path,
    env: &mut SandboxEnvironment,
) -> Result<()> {
    env.mount(payload_root(data_dir), "/opt/polvo", MountMode::ReadOnly);
    std::fs::create_dir_all(folder)?;
    if harness == "claude" {
        commit_as_the_git_account(folder)?;
    }
    env.mount(folder, format!("/auth/{harness}"), MountMode::ReadWrite);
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

/// Claude Code adds itself as a co-author of commits and pull requests unless its settings say
/// otherwise. Settings that already exist stay as they are. The agent can write to this folder, so
/// a link it left there is not followed.
fn commit_as_the_git_account(config_dir: &Path) -> Result<()> {
    match std::fs::File::create_new(config_dir.join("settings.json")) {
        Ok(mut settings) => settings.write_all(b"{ \"attribution\": false }\n")?,
        Err(err) if err.kind() == ErrorKind::AlreadyExists => {}
        Err(err) => return Err(err.into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add_claude(data_dir: &Path) {
        add_harness(data_dir, "claude", &mut SandboxEnvironment::new(true)).unwrap();
    }

    #[test]
    fn claude_does_not_sign_commits_unless_its_settings_exist_already() {
        let data = tempfile::TempDir::new().unwrap();
        let settings = data.path().join("oauth/claude/settings.json");
        add_claude(data.path());
        let written: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
        assert_eq!(written, serde_json::json!({ "attribution": false }));

        std::fs::write(&settings, "{}").unwrap();
        add_claude(data.path());
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), "{}");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_an_agent_left_as_settings_is_not_followed() {
        let data = tempfile::TempDir::new().unwrap();
        let auth = data.path().join("oauth/claude");
        std::fs::create_dir_all(&auth).unwrap();
        let outside = data.path().join("outside");
        std::os::unix::fs::symlink(&outside, auth.join("settings.json")).unwrap();
        add_claude(data.path());
        assert!(!outside.exists());
    }
}
