use std::process::Stdio;

use anyhow::{Context, Result};
use tokio::process::{Child, Command};

use super::client::AcpTurnResult;
use super::client::run_stdio_turn;

pub async fn run_host_command_turn(
    argv: &[String],
    cwd: &str,
    system_prompt: &str,
    user_text: &str,
    resume_session: Option<&str>,
    model: Option<&str>,
    mcp_servers: &serde_json::Value,
) -> Result<(Child, AcpTurnResult)> {
    if argv.is_empty() {
        anyhow::bail!("ACP command is empty");
    }
    let mut child = Command::new(&argv[0])
        .args(&argv[1..])
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .with_context(|| format!("failed to start ACP command {}", argv[0]))?;
    let mut stdin = child
        .stdin
        .take()
        .context("ACP command stdin was not piped")?;
    let stdout = child
        .stdout
        .take()
        .context("ACP command stdout was not piped")?;
    let result = run_stdio_turn(
        &mut stdin,
        stdout,
        cwd,
        system_prompt,
        user_text,
        resume_session,
        model,
        mcp_servers,
    )
    .await?;
    Ok((child, result))
}
