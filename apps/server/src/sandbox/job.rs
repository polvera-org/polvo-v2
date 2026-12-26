//! Sandboxes for Polvo's own jobs: installs, sign-ins and the wiki search.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::{Context, Result, anyhow, bail};
use sandcrab_agent::engine::SandboxSpawner;
use sandcrab_sdk::{Output, ProcessOutcome, ProcessSpec, Sandbox, Sandcrab, StdinMode};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::JoinHandle;

use super::why_it_ended::why_it_ended;
use super::{SandboxEnvironment, SandcrabInstall};
use crate::config::sandbox_command;

/// Dropping it stops the sandbox and all that runs in it.
pub(crate) struct JobSandbox {
    env: SandboxEnvironment,
    host: Host,
}

enum Host {
    Sandcrab(Box<(Sandbox, Sandcrab)>),
    StandIn(PathBuf),
}

/// A program in a [`JobSandbox`]. Dropping it stops the program, a moment later: `stop` waits.
pub(crate) struct Program {
    /// Dropping it closes the stdin of the program.
    pub(crate) input: Option<UnboundedSender<String>>,
    pub(crate) output: UnboundedReceiver<Vec<u8>>,
    end: JoinHandle<End>,
}

pub(crate) struct End {
    /// False when the sandbox was gone before the program could start.
    pub(crate) started: bool,
    pub(crate) success: bool,
    /// The last of its stderr, or why it did not run.
    pub(crate) error: String,
}

impl JobSandbox {
    pub(crate) async fn start(data_dir: &Path, env: SandboxEnvironment) -> Result<Self> {
        if let Some(program) = sandbox_command() {
            let host = Host::StandIn(program.into());
            return Ok(Self { env, host });
        }
        let spawner = SandcrabInstall::detect().spawner(data_dir, &env)?;
        let sandbox = spawner.spawn().await.map_err(|err| anyhow!(err))?;
        let host = Host::Sandcrab(Box::new((sandbox, spawner.sandcrab)));
        Ok(Self { env, host })
    }

    pub(crate) fn spawn(&self, argv: &[&str]) -> Result<Program> {
        let (input, stdin) = unbounded_channel();
        let (stdout, output) = unbounded_channel();
        let end = match &self.host {
            Host::Sandcrab(host) => {
                let mut spec = ProcessSpec::new(argv.iter().copied()).stdin(StdinMode::Pipe);
                spec.env = self.env.variables.clone();
                let (process, chunks) = host.0.spawn(spec)?;
                let names = names(argv, &self.env);
                tokio::spawn(follow_process(process, chunks, stdin, stdout, names))
            }
            Host::StandIn(program) => {
                let folders = self.env.mounts.iter().map(|mount| {
                    format!(
                        "{}={}",
                        mount.guest_path.display(),
                        mount.host_path.display()
                    )
                });
                let child = Command::new(program)
                    .args(folders)
                    .arg("--")
                    .args(argv)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .kill_on_drop(true)
                    .spawn()
                    .context("failed to start the stand-in of the sandbox")?;
                tokio::spawn(follow_child(child, stdin, stdout))
            }
        };
        let input = Some(input);
        Ok(Program { input, output, end })
    }

    /// Runs a program to its end, and fails with its last errors if it fails.
    pub(crate) async fn run(&self, argv: &[&str], mut on_output: impl FnMut(&str)) -> Result<()> {
        let mut program = self.spawn(argv)?;
        program.input = None;
        while let Some(chunk) = program.output.recv().await {
            on_output(&String::from_utf8_lossy(&chunk));
        }
        let end = program.end().await;
        if !end.success {
            let error = end.error.trim();
            let start = error.char_indices().rev().nth(399).map_or(0, |(at, _)| at);
            bail!("{}", &error[start..]);
        }
        Ok(())
    }

    pub(crate) async fn stop(&self) {
        if let Host::Sandcrab(host) = &self.host
            && let Err(err) = host.1.shutdown().await
        {
            tracing::warn!(error = %err, "a sandbox did not stop");
        }
    }
}

/// Runs one program in a sandbox of its own.
pub(crate) async fn run_job(
    data_dir: &Path,
    env: SandboxEnvironment,
    argv: &[&str],
    on_output: impl FnMut(&str),
) -> Result<()> {
    let sandbox = JobSandbox::start(data_dir, env).await?;
    let result = sandbox.run(argv, on_output).await;
    sandbox.stop().await;
    result
}

impl Program {
    pub(crate) fn finished(&self) -> bool {
        self.end.is_finished()
    }

    pub(crate) async fn end(&mut self) -> End {
        (&mut self.end).await.unwrap_or_else(|err| End {
            started: true,
            success: false,
            error: err.to_string(),
        })
    }

    /// Stops the program if it still runs. It has been told to end when this returns.
    pub(crate) async fn stop(mut self) {
        // One that has ended may have been asked for its end already, and is asked only once.
        if !self.end.is_finished() {
            self.end.abort();
            let _ = (&mut self.end).await;
        }
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        self.end.abort();
    }
}

/// The program and the folder it starts in, for [`why_it_ended`].
fn names(argv: &[&str], env: &SandboxEnvironment) -> (String, String) {
    let program = argv.first().copied().unwrap_or_default();
    (program.to_string(), env.default_cwd.clone())
}

async fn follow_process(
    process: sandcrab_sdk::Process,
    mut chunks: sandcrab_sdk::OutputStream,
    mut stdin: UnboundedReceiver<String>,
    stdout: UnboundedSender<Vec<u8>>,
    names: (String, String),
) -> End {
    let write = async {
        while let Some(text) = stdin.recv().await {
            if process.write(text).await.is_err() {
                return;
            }
        }
        let _ = process.close_stdin().await;
    };
    let read = async {
        while let Some(chunk) = chunks.next().await {
            if let Output::Stdout(bytes) = chunk {
                let _ = stdout.send(bytes);
            }
        }
        process.exit().await
    };
    ended(&finish(write, read).await, &names)
}

fn ended(outcome: &ProcessOutcome, (program, cwd): &(String, String)) -> End {
    let error = why_it_ended(outcome, program, cwd);
    End {
        started: !matches!(outcome, ProcessOutcome::Unavailable(_)),
        success: outcome.success(),
        error,
    }
}

async fn follow_child(
    mut child: tokio::process::Child,
    mut stdin: UnboundedReceiver<String>,
    stdout: UnboundedSender<Vec<u8>>,
) -> End {
    let mut pipe = child.stdin.take().expect("piped stdin");
    let mut out = child.stdout.take().expect("piped stdout");
    let mut err = child.stderr.take().expect("piped stderr");
    let write = async move {
        while let Some(text) = stdin.recv().await {
            if pipe.write_all(text.as_bytes()).await.is_err() {
                return;
            }
        }
    };
    let read = async {
        let mut error = String::new();
        let read_out = async {
            let mut buf = vec![0; 4096];
            while let Ok(n @ 1..) = out.read(&mut buf).await {
                let _ = stdout.send(buf[..n].to_vec());
            }
        };
        let _ = tokio::join!(read_out, err.read_to_string(&mut error));
        End {
            started: true,
            success: child.wait().await.is_ok_and(|status| status.success()),
            error,
        }
    };
    finish(write, read).await
}

/// Runs `write` beside `read`, until `read` ends.
async fn finish<T>(write: impl Future<Output = ()>, read: impl Future<Output = T>) -> T {
    let write = async {
        write.await;
        std::future::pending().await
    };
    tokio::select! {
        done = read => done,
        never = write => never,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sandcrab_sdk::MountMode;
    use sandcrab_sdk::protocol::SpawnTarget;

    use super::*;

    #[test]
    fn a_program_that_did_not_start_is_told_by_its_own_name_and_folder() {
        let mut env = SandboxEnvironment::new(false);
        env.default_cwd = "/extension".to_string();
        let names = names(&["no-such-program", "an-argument"], &env);
        let cases = [
            (
                SpawnTarget::Program,
                "the program `no-such-program`, or something it needs to start, was not found in \
                 the sandbox",
            ),
            (
                SpawnTarget::Cwd,
                "the working folder `/extension` was not found in the sandbox",
            ),
        ];
        for (what, expected) in cases {
            let errno = "ENOENT".to_string();
            let end = ended(&ProcessOutcome::SpawnFailed { errno, what }, &names);
            assert_eq!(end.error, expected);
        }
    }

    /// Waits until the program in the sandbox has stopped changing its file.
    async fn until_still(file: &Path) {
        for _ in 0..60 {
            let before = std::fs::read_to_string(file).unwrap();
            tokio::time::sleep(Duration::from_secs(1)).await;
            if std::fs::read_to_string(file).unwrap() == before {
                return;
            }
        }
        panic!("the program still runs");
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "requires Docker and sandcrab/general:0.1.0"]
    async fn a_dropped_program_and_a_dropped_sandbox_stop() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let out = root.join("out");
        std::fs::create_dir(&out).unwrap();
        let mut env = SandboxEnvironment::new(false);
        env.mount(&out, "/out", MountMode::ReadWrite);
        let sandbox = JobSandbox::start(&root.join("data"), env).await.unwrap();

        let failed = sandbox.run(&["sh", "-c", "echo why >&2; exit 3"], |_| {});
        assert_eq!(failed.await.unwrap_err().to_string(), "why");

        let mut cat = sandbox.spawn(&["cat"]).unwrap();
        cat.input.as_ref().unwrap().send("hello\n".into()).unwrap();
        assert_eq!(cat.output.recv().await.unwrap(), b"hello\n");
        cat.input = None;
        assert!(cat.end().await.success, "cat did not see the end of stdin");

        let beat = |name: &str| {
            let script = format!("while echo x >> /out/{name}; do echo; sleep 0.1; done");
            let program = sandbox.spawn(&["sh", "-c", &script]).unwrap();
            (program, out.join(name))
        };
        let (mut first, first_file) = beat("first");
        let (mut second, second_file) = beat("second");
        first.output.recv().await.unwrap();
        second.output.recv().await.unwrap();

        drop(first);
        until_still(&first_file).await;
        let before = std::fs::read_to_string(&second_file).unwrap();
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_ne!(std::fs::read_to_string(&second_file).unwrap(), before);

        // The sandbox goes first, so it is what stops the program.
        drop(sandbox);
        until_still(&second_file).await;
    }
}
