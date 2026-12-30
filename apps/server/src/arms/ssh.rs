//! `ssh` from a turn's sandbox into a workbench. Nothing listens in the workbench: each connection
//! is the input and output of an `sshd` that the hub starts there for it (Sandcrab's
//! `docs/server.md`, "SSH into a sandbox").

use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use sandcrab_sdk::StdinMode;
use sandcrab_sdk::core::{ProcessEvent, ProcessOutput, ProcessStdin};
use sandcrab_sdk::protocol::ProcessOpenParams;
use sandcrab_sdk::protocol::api::{ApiError, LimitExceededData, ProcessSpawnParams};
use sandcrab_sdk::server_client::{ServerClient, ServerClientError};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, split};
use tokio::time::{sleep, timeout};
use uuid::Uuid;

use super::connected::ConnectedArms;
use super::join::printable;
use super::relay::MAX_CHUNK;
use super::ssh_folder::SshFolder;
use super::streams::CALL_WAIT;
use super::workbenches::WorkbenchId;
use super::{GOODBYE_WAIT, MAX_PROCESSES};
use crate::types::{ArmId, SpaceId};

/// How long a connection has to say which workbench it is for.
const HOST_WAIT: Duration = Duration::from_secs(10);
/// The longest host is a name of 63 letters, an arm's id and `.arm`.
const MAX_HOST: usize = 128;
/// How often an open connection looks whether its chat may still have it.
const CHAT_CHECK: Duration = Duration::from_secs(1);
const OUTSIDE: &str = "A chat with a message from outside has no way to a workbench.";
pub(super) const NO_HOST: &str = "This is no host of a workbench.";
const HOME: &str = "/home/sandcrab";
const PATH: &str =
    "/home/sandcrab/.local/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";
/// What the image of the `general` template sets. `sshd` gives a session none of it by itself, and
/// without it Playwright does not find its browsers. The live test compares it with the image.
const IMAGE_VARIABLES: [(&str, &str); 14] = [
    ("PATH", PATH),
    ("LANG", "C.UTF-8"),
    ("LC_ALL", "C.UTF-8"),
    ("DEBIAN_FRONTEND", "noninteractive"),
    ("XDG_CACHE_HOME", "/home/sandcrab/.cache"),
    ("XDG_CONFIG_HOME", "/home/sandcrab/.config"),
    ("XDG_DATA_HOME", "/home/sandcrab/.local/share"),
    ("NODE_PATH", "/usr/local/lib/node_modules"),
    ("NPM_CONFIG_UPDATE_NOTIFIER", "false"),
    ("NPM_CONFIG_FUND", "false"),
    ("PLAYWRIGHT_BROWSERS_PATH", "/opt/ms-playwright"),
    ("AGENT_BROWSER_EXECUTABLE_PATH", "/usr/local/bin/chromium"),
    ("AGENT_BROWSER_SOCKET_DIR", "/tmp/agent-browser"),
    ("UV_LINK_MODE", "copy"),
];
/// Takes the key that may log in from its input, and prints the public host key, or `NO_SSHD`. It
/// keeps the host key that is there, so a second open changes nothing for who is connected.
const SET_UP: &str = r#"set -e; umask 077; d=/home/sandcrab/.polvo; mkdir -p "$d"; chmod 700 "$d"
cat > "$d/new"; mv "$d/new" "$d/authorized_keys"
[ -x /usr/sbin/sshd ] || { echo no sshd; exit; }
ssh-keygen -y -f "$d/host_key" 2>/dev/null </dev/null || {
  rm -f "$d/host_key"; ssh-keygen -q -t ed25519 -N '' -f "$d/host_key"; ssh-keygen -y -f "$d/host_key"
}"#;
const NO_SSHD: &str = "no sshd\n";
/// The key is the only way in, and nothing is forwarded, the client's agent included. The home of
/// the image is writable by everyone, which `StrictModes` would refuse; the folder in it is not.
const SSHD: [&str; 25] = [
    "/usr/sbin/sshd",
    "-i",
    "-e",
    "-f",
    "/dev/null",
    "-o",
    "HostKey=/home/sandcrab/.polvo/host_key",
    "-o",
    "AuthorizedKeysFile=/home/sandcrab/.polvo/authorized_keys",
    "-o",
    "StrictModes=no",
    "-o",
    "Subsystem=sftp internal-sftp",
    "-o",
    "DisableForwarding=yes",
    "-o",
    "PasswordAuthentication=no",
    "-o",
    "KbdInteractiveAuthentication=no",
    "-o",
    "PermitRootLogin=no",
    "-o",
    // The calls that share a connection at once. `ssh` opens another for one more.
    "MaxSessions=64",
    "-o",
    // The variables of the image come here, all in one: `sshd` ignores a second `SetEnv`.
    "SetEnv=",
];

type Running = (ProcessStdin, ProcessOutput);

impl ConnectedArms {
    /// Lets the agents of the space into a workbench: its key goes in, its host key comes back.
    /// It repairs whatever of that is missing on either side. False when the workbench has no SSH
    /// server: its image is too old.
    pub(super) async fn let_in(
        &self,
        id: &WorkbenchId,
        sandbox: &str,
        home: &Path,
    ) -> Result<bool> {
        let (folder, host) = (SshFolder::open(home)?, id.host());
        let key = folder.key(&host)?;
        let program = ["/bin/sh", "-c", SET_UP].map(String::from).to_vec();
        let (mut input, output) = self.start_in(&id.arm, sandbox, program).await?;
        let setting_up = async {
            input.write(key.as_bytes()).await?;
            input.close().await?;
            read_all(output).await
        };
        let said = timeout(CALL_WAIT, setting_up)
            .await
            .context("the workbench did not answer")??;
        if said == NO_SSHD {
            return Ok(false);
        }
        folder.trust(&host, &host_key(&said)?)?;
        Ok(true)
    }

    /// Carries one connection of `ssh` to a workbench of this space, until either side ends it.
    /// Its first line names the host that `open_workbench` gave. The answer is an empty line, and
    /// then `sshd` speaks, or a line that says why not.
    ///
    /// `outside` is whether the chat holds a message from outside. One can come while the turn runs,
    /// and later calls share this connection, so it ends then.
    pub async fn carry_ssh(
        &self,
        space: &SpaceId,
        mut ssh: DuplexStream,
        outside: impl Fn() -> bool,
    ) {
        let reached = async {
            let host = timeout(HOST_WAIT, read_host(&mut ssh)).await;
            let host = host.ok().context("No host was named.")??;
            ensure!(!outside(), OUTSIDE);
            let id = WorkbenchId::of_host(&host, space)?;
            let sandbox = self.workbench(&id).await?.context(
                "The space has no such workbench. It ends when the arm restarts, and the owner or an agent of the space can remove it. Open it again with `open_workbench`.",
            )?;
            let mut sshd = SSHD.map(String::from).to_vec();
            let variables = IMAGE_VARIABLES.map(|(name, value)| format!("{name}={value}"));
            sshd.last_mut()
                .expect("it has options")
                .push_str(&variables.join(" "));
            self.start_in(&id.arm, &sandbox, sshd).await
        };
        match reached.await {
            Ok(sshd) => {
                if ssh.write_all(b"\n").await.is_ok() {
                    tokio::select! {
                        () = carry(ssh, sshd) => {}
                        () = async { while !outside() { sleep(CHAT_CHECK).await } } => {}
                    }
                }
            }
            Err(why) => {
                let why = printable(&format!("{why:#}"));
                let _ = ssh.write_all(format!("{why}\n").as_bytes()).await;
            }
        }
    }

    /// Starts a program in a workbench. It ends when what this returns is dropped.
    async fn start_in(&self, arm: &ArmId, sandbox: &str, argv: Vec<String>) -> Result<Running> {
        let mut open = ProcessOpenParams::new(Uuid::new_v4().to_string(), argv);
        open.env = [("PATH", PATH), ("HOME", HOME)]
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .into();
        open.stdin = StdinMode::Pipe;
        let program = ProcessSpawnParams {
            sandbox_id: sandbox.to_string(),
            open,
        };
        let started = self.ask_sandcrab(arm, async |client: ServerClient| {
            match client.spawn(&program).await {
                Err(ServerClientError::Refused(ApiError::LimitExceeded(LimitExceededData {
                    what,
                    ..
                }))) if what == "processes" => Ok(None),
                started => started.map(Some),
            }
        });
        started.await?.with_context(|| {
            format!(
                "The workbench has {MAX_PROCESSES} SSH connections, as many as it can have. End \
                 one of them first."
            )
        })
    }
}

async fn read_host(ssh: &mut DuplexStream) -> Result<String> {
    let mut host = Vec::new();
    loop {
        match ssh.read_u8().await.ok().context("No host was named.")? {
            b'\n' => return String::from_utf8(host).ok().context(NO_HOST),
            byte => host.push(byte),
        }
        ensure!(host.len() <= MAX_HOST, NO_HOST);
    }
}

/// Each side reads on only when it has written, so a slow reader makes the other end wait.
async fn carry(ssh: DuplexStream, (mut input, mut output): Running) {
    let (mut from_ssh, mut to_ssh) = split(ssh);
    let inward = async {
        let mut chunk = vec![0; MAX_CHUNK];
        while let Ok(read @ 1..) = from_ssh.read(&mut chunk).await {
            // `sshd` always takes what comes. One that was halted must not keep this here.
            let written = timeout(CALL_WAIT, input.write(&chunk[..read])).await;
            if !matches!(written, Ok(Ok(()))) {
                return;
            }
        }
        // `ssh` is gone. What it started has a moment to end by itself.
        let closing = async {
            let _ = input.close().await;
            sleep(GOODBYE_WAIT).await;
        };
        let _ = timeout(GOODBYE_WAIT, closing).await;
    };
    let outward = async {
        while let Ok(Some(ProcessEvent::Stdout(bytes))) = output.next().await {
            if to_ssh.write_all(&bytes).await.is_err() {
                return;
            }
        }
    };
    tokio::select! {
        () = inward => {}
        () = outward => {}
    }
}

/// What a short program printed. One that fails or prints too much is an error.
async fn read_all(mut output: ProcessOutput) -> Result<String> {
    let mut said = Vec::new();
    loop {
        match output.next().await?.context("the workbench ended")? {
            ProcessEvent::Stdout(bytes) => said.extend(bytes),
            ProcessEvent::Stderr(_) => {}
            ProcessEvent::Exit(exit) if exit.code == Some(0) => {
                return Ok(String::from_utf8(said)?);
            }
            ProcessEvent::Exit(exit) => bail!(
                "the workbench could not be set up for SSH: {}",
                printable(&exit.stderr_tail)
            ),
        }
        ensure!(said.len() <= 4096, "the workbench said too much");
    }
}

/// The arm could say anything, and this goes into a file that `ssh` reads.
fn host_key(said: &str) -> Result<String> {
    let base64 = |byte: u8| byte.is_ascii_alphanumeric() || b"+/=".contains(&byte);
    let mut words = said.lines().next().unwrap_or_default().split(' ');
    match (words.next(), words.next()) {
        (Some("ssh-ed25519"), Some(key)) if !key.is_empty() && key.bytes().all(base64) => {
            Ok(format!("ssh-ed25519 {key}"))
        }
        _ => bail!("the workbench gave no host key"),
    }
}

#[cfg(test)]
mod tests {
    use super::host_key;

    #[test]
    fn only_a_host_key_is_taken_for_one() {
        for said in [
            "ssh-ed25519 AAAA/+=\n",
            "ssh-ed25519 AAAA/+= a comment\n* ssh-ed25519 BB\n",
        ] {
            assert_eq!(host_key(said).unwrap(), "ssh-ed25519 AAAA/+=");
        }
        for said in [
            "",
            "ssh-ed25519",
            "ssh-ed25519 ",
            "ssh-rsa AAAA",
            "ssh-ed25519 AA\t*",
            "\nssh-ed25519 AAAA",
            "ssh-ed25519 \u{e9}",
        ] {
            assert!(host_key(said).is_err(), "{said:?}");
        }
    }
}
