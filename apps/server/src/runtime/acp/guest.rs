use std::collections::BTreeMap;
use std::sync::Arc;

use anyhow::{Result, anyhow};
use sandcrab_agent::engine::TurnOutcome;
use sandcrab_sdk::{Output, ProcessSpec, Sandbox, StdinMode};
use tokio::io::{AsyncReadExt, AsyncWriteExt, duplex};
use tokio::sync::watch;

use super::client::{AcpTurn, SignInEnded, explain_exit, run_stdio_turn};
use crate::runtime::turn_output::TurnOutput;

/// Runs the turn with an agent in the sandbox.
pub async fn run_sandbox_turn(
    sandbox: &Sandbox,
    argv: &[String],
    variables: &BTreeMap<String, String>,
    turn: &AcpTurn<'_>,
    cancel: &mut watch::Receiver<bool>,
    output: &mut TurnOutput<'_>,
) -> Result<TurnOutcome> {
    let mut spec = ProcessSpec::new(argv.iter().cloned())
        .cwd(turn.cwd)
        .stdin(StdinMode::Pipe);
    // The process starts with an empty environment, not with the one of the sandbox.
    for (key, value) in variables {
        spec = spec.env(key, value);
    }
    // Only the process of the agent gets the token, not the settings of the sandbox.
    if let Some(token) = turn.token {
        spec = spec.env("CLAUDE_CODE_OAUTH_TOKEN", token.secret());
    }
    let (process, mut chunks) = sandbox
        .spawn(spec)
        .map_err(|e| anyhow!("failed to start the agent in the sandbox: {e}"))?;
    let process = Arc::new(process);

    let (stdin, mut guest_stdin) = duplex(64 * 1024);
    let (mut guest_stdout, stdout) = duplex(64 * 1024);
    let writer = process.clone();
    tokio::spawn(async move {
        let mut buf = vec![0u8; 4096];
        loop {
            match guest_stdin.read(&mut buf).await {
                Ok(0) | Err(_) => {
                    let _ = writer.close_stdin().await;
                    break;
                }
                Ok(n) => {
                    if writer.write(buf[..n].to_vec()).await.is_err() {
                        break;
                    }
                }
            }
        }
    });
    tokio::spawn(async move {
        while let Some(chunk) = chunks.next().await {
            if let Output::Stdout(bytes) = chunk
                && guest_stdout.write_all(&bytes).await.is_err()
            {
                break;
            }
        }
    });
    let mut result = run_stdio_turn(stdin, stdout, turn, cancel, output).await;
    if turn.token.is_some()
        && let Err(error) = &mut result
        && let Some(ended) = error.downcast_mut::<SignInEnded>()
    {
        // Another process may go on in this session, and two must not work in it.
        if !process.cancel(None).await.tree_clean {
            ended.session = None;
            ended.text += ", and the agent did not stop";
        }
        return result;
    }
    let stderr = async {
        let exit = process.exit().await;
        match exit.exit_record() {
            Some(record) => record.stderr_tail.clone(),
            None => format!("{exit:?}"),
        }
    };
    explain_exit(result, turn.token, stderr).await
}
