use std::process::Stdio;

use anyhow::{Context, Result};
use sandcrab_agent::engine::TurnOutcome;
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::sync::watch;

use super::client::{AcpTurn, explain_exit, run_stdio_turn};
use crate::runtime::turn_output::TurnOutput;

/// Runs the turn with an agent on the host, for tests and development.
pub async fn run_host_turn(
    argv: &[String],
    turn: &AcpTurn<'_>,
    cancel: &mut watch::Receiver<bool>,
    output: &mut TurnOutput<'_>,
) -> Result<TurnOutcome> {
    let (program, args) = argv.split_first().context("ACP command is empty")?;
    let mut child = Command::new(program)
        .args(args)
        .current_dir(turn.cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .with_context(|| format!("failed to start ACP command {program}"))?;
    let stdin = child.stdin.take().context("stdin was not piped")?;
    let stdout = child.stdout.take().context("stdout was not piped")?;
    let mut stderr = child.stderr.take().context("stderr was not piped")?;
    let errors = tokio::spawn(async move {
        let mut bytes = Vec::new();
        let _ = stderr.read_to_end(&mut bytes).await;
        String::from_utf8_lossy(&bytes).into_owned()
    });
    let result = run_stdio_turn(stdin, stdout, turn, cancel, output).await;
    explain_exit(result, turn.token, async {
        errors.await.unwrap_or_default()
    })
    .await
}
