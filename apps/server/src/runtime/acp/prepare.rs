use std::path::Path;

use anyhow::{Result, bail};
use sandcrab_sdk::MountMode;

use crate::runtime::crab::TurnEnvironment;
use crate::vendor::ensure_guest_payloads;

/// Install the programs of a harness and check that it is signed in.
pub async fn install_harness(data_dir: &Path, harness: &str) -> Result<()> {
    ensure_guest_payloads(data_dir).await?;
    require_guest_login(data_dir, harness).await
}

/// Add the programs, the login and the variables of a harness to the turn.
pub fn add_harness(data_dir: &Path, harness: &str, env: &mut TurnEnvironment) -> Result<()> {
    env.mount(
        crate::vendor::payload_root(data_dir),
        "/opt/polvo",
        MountMode::ReadOnly,
    );
    let auth = data_dir.join("oauth").join(harness);
    std::fs::create_dir_all(&auth)?;
    env.mount(auth, format!("/auth/{harness}"), MountMode::ReadWrite);
    env.set("DISABLE_AUTOUPDATER", "1");
    env.set("DISABLE_UPDATES", "1");
    if harness == "claude" {
        env.set("CLAUDE_CONFIG_DIR", "/auth/claude");
        env.set("CLAUDE_CODE_EXECUTABLE", crate::vendor::GUEST_CLAUDE);
        env.set("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1");
        env.set("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS", "1");
    }
    if harness == "antigravity" {
        env.set("AGY_CLI_DISABLE_AUTO_UPDATE", "true");
    }
    Ok(())
}

async fn require_guest_login(data_dir: &Path, harness: &str) -> Result<()> {
    let auth = data_dir.join("oauth").join(harness);
    match harness {
        "claude" => {
            if guest_claude_logged_in(data_dir).await {
                return Ok(());
            }
            bail!(
                "Claude Code is not signed in for the sandbox. Open Settings → Credentials and sign in to Claude Code again."
            );
        }
        "antigravity" => {
            if auth
                .join("antigravity-cli")
                .join("antigravity-oauth-token")
                .is_file()
            {
                return Ok(());
            }
            bail!(
                "Antigravity is not signed in for the sandbox. Open Settings → Credentials and sign in to Antigravity again."
            );
        }
        _ => Ok(()),
    }
}

async fn guest_claude_logged_in(data_dir: &Path) -> bool {
    let payload = crate::vendor::payload_root(data_dir);
    let auth = data_dir.join("oauth").join("claude");
    let output = tokio::process::Command::new("docker")
        .args([
            "run",
            "--rm",
            "--network=none",
            "-v",
            &format!("{}:/opt/polvo:ro", payload.display()),
            "-v",
            &format!("{}:/auth", auth.display()),
            "-e",
            "HOME=/tmp",
            "-e",
            "CLAUDE_CONFIG_DIR=/auth",
            &crate::vendor::guest_image(),
            crate::vendor::GUEST_CLAUDE,
            "auth",
            "status",
        ])
        .output()
        .await;
    output
        .ok()
        .and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok())
        .and_then(|v| v.get("loggedIn").and_then(|b| b.as_bool()))
        .unwrap_or(false)
}
