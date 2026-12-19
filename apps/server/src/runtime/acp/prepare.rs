use std::path::Path;

use anyhow::{Result, bail};
use sandcrab_sdk::{MountMode, NetworkPolicy};

use crate::runtime::crab::sandbox::MountEntry;
use crate::vendor::{ensure_guest_payloads, payload_ready};

pub async fn prepare_guest_launch(
    data_dir: &Path,
    harness: &str,
    mounts: &mut Vec<MountEntry>,
) -> Result<NetworkPolicy> {
    ensure_guest_payloads(data_dir).await?;
    if !payload_ready(data_dir) {
        bail!("pinned guest vendor payloads are not installed");
    }
    require_guest_login(data_dir, harness).await?;
    mounts.push(MountEntry {
        host_path: crate::vendor::payload_root_for(data_dir),
        guest_path: "/opt/polvo".into(),
        mode: MountMode::ReadOnly,
    });
    let auth = data_dir.join("oauth").join(harness);
    std::fs::create_dir_all(&auth)?;
    mounts.push(MountEntry {
        host_path: auth,
        guest_path: format!("/auth/{harness}").into(),
        mode: MountMode::ReadWrite,
    });
    Ok(NetworkPolicy::Unrestricted)
}

pub fn guest_env(harness: &str) -> Vec<(String, String)> {
    let mut env = vec![
        (
            "PATH".into(),
            "/opt/polvo/node/bin:/opt/polvo/bin:/usr/local/bin:/usr/bin:/bin".into(),
        ),
        ("HOME".into(), "/home/sandcrab".into()),
        ("DISABLE_AUTOUPDATER".into(), "1".into()),
        ("DISABLE_UPDATES".into(), "1".into()),
    ];
    if harness == "claude" {
        env.extend([
            ("CLAUDE_CONFIG_DIR".into(), "/auth/claude".into()),
            (
                "CLAUDE_CODE_EXECUTABLE".into(),
                crate::vendor::GUEST_CLAUDE.into(),
            ),
            ("CLAUDE_CODE_DISABLE_AUTO_MEMORY".into(), "1".into()),
            ("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS".into(), "1".into()),
        ]);
    }
    if harness == "antigravity" {
        env.push(("AGY_CLI_DISABLE_AUTO_UPDATE".into(), "true".into()));
    }
    env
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
    let payload = crate::vendor::payload_root_for(data_dir);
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
