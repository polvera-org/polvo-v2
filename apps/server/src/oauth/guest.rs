use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::vendor::{Container, GUEST_AGY, GUEST_CLAUDE, guest_image, payload_root};

pub fn docker_login_argv(
    data_dir: &Path,
    provider: &str,
    container: &Container,
) -> Result<(PathBuf, Vec<String>)> {
    let payload = payload_root(data_dir);
    let auth = data_dir.join("oauth").join(provider);
    std::fs::create_dir_all(&auth)?;
    let image = guest_image();
    let mut args = vec![
        "run".into(),
        "--rm".into(),
        "--name".into(),
        container.name().into(),
        "-i".into(),
        "--network=bridge".into(),
        "-v".into(),
        format!("{}:/opt/polvo:ro", payload.display()),
        "-v".into(),
        format!("{}:/auth", auth.display()),
        "-e".into(),
        "HOME=/tmp".into(),
        "-e".into(),
        "PATH=/opt/polvo/bin:/usr/local/bin:/usr/bin:/bin".into(),
    ];
    match provider {
        "claude" => {
            args.extend([
                "-e".into(),
                "CLAUDE_CONFIG_DIR=/auth".into(),
                "-e".into(),
                "DISABLE_AUTOUPDATER=1".into(),
                image,
                GUEST_CLAUDE.into(),
                "auth".into(),
                "login".into(),
                "--claudeai".into(),
            ]);
        }
        "antigravity" => {
            args.extend([
                "-e".into(),
                "AGY_CLI_DISABLE_AUTO_UPDATE=true".into(),
                image,
                GUEST_AGY.into(),
                "acp".into(),
                "--login".into(),
                "--gemini-dir".into(),
                "/auth".into(),
            ]);
        }
        other => bail!("unsupported guest login provider {other}"),
    }
    Ok((PathBuf::from("docker"), args))
}

pub fn docker_claude_status_argv(data_dir: &Path) -> Vec<String> {
    let payload = payload_root(data_dir);
    let auth = data_dir.join("oauth").join("claude");
    vec![
        "run".into(),
        "--rm".into(),
        "--network=none".into(),
        "-v".into(),
        format!("{}:/opt/polvo:ro", payload.display()),
        "-v".into(),
        format!("{}:/auth", auth.display()),
        "-e".into(),
        "HOME=/tmp".into(),
        "-e".into(),
        "CLAUDE_CONFIG_DIR=/auth".into(),
        guest_image(),
        GUEST_CLAUDE.into(),
        "auth".into(),
        "status".into(),
    ]
}
