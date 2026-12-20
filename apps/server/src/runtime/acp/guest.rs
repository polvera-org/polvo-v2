use std::collections::BTreeMap;
use std::sync::Arc;

use anyhow::Result;
use sandcrab_agent::engine::SandboxSpawner;
use sandcrab_sdk::{Output, Process, ProcessSpec, Sandbox, StderrMode, StdinMode};
use tokio::io::{AsyncReadExt, AsyncWriteExt, duplex};

use crate::runtime::crab::SpaceSandboxSpawner;

pub struct GuestAcpHandle {
    pub sandbox: Sandbox,
    pub process: Arc<Process>,
}

pub async fn spawn_guest_acp(
    spawner: &SpaceSandboxSpawner,
    argv: &[String],
    cwd: &str,
    variables: &BTreeMap<String, String>,
) -> Result<(
    GuestAcpHandle,
    tokio::io::DuplexStream,
    tokio::io::DuplexStream,
)> {
    let sandbox = spawner.spawn().await.map_err(|e| anyhow::anyhow!(e))?;
    let mut spec = ProcessSpec::new(argv.iter().cloned())
        .cwd(cwd)
        .stdin(StdinMode::Pipe)
        .stderr(StderrMode::Stream);
    // The process starts with an empty environment, not with the one of the sandbox.
    for (key, value) in variables {
        spec = spec.env(key, value);
    }
    let (process, mut output) = sandbox
        .spawn(spec)
        .map_err(|e| anyhow::anyhow!("failed to spawn guest ACP process: {e}"))?;
    let process = Arc::new(process);

    let (host_stdin, mut guest_stdin) = duplex(64 * 1024);
    let (mut guest_stdout, host_stdout) = duplex(64 * 1024);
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
        while let Some(chunk) = output.next().await {
            if let Output::Stdout(bytes) = chunk
                && guest_stdout.write_all(&bytes).await.is_err()
            {
                break;
            }
        }
    });
    Ok((GuestAcpHandle { sandbox, process }, host_stdin, host_stdout))
}
