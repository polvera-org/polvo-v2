use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Error, Result};
#[cfg(not(target_os = "macos"))]
use sandcrab_sdk::docker::DockerTransport;
use sandcrab_sdk::{SandboxError, SandcrabBuilder};
use sandcrab_server::{BackendName, LimitsConfig, Server, ServerConfig, ServerError};
use tokio::time::timeout;

use super::join::{create_folder, printable};
use crate::sandbox::{SANDBOX_TEMPLATE, SandcrabInstall};

/// The sandboxes that an arm runs at once.
pub(super) const MAX_SANDBOXES: u32 = 4;
/// The most that one sandbox can take. The `general` template asks for less or the same: with more,
/// a sandbox that names no size would be refused. A workbench asks for all of it.
pub(super) const MAX_CPUS: u32 = 2;
pub(super) const MAX_MEMORY_MB: u64 = 4096;
/// The user and the group of the `general` template, which a hub may name for a sandbox.
const SANDBOX_USER: [u32; 2] = [1000, 1000];
/// Removing what an arm that was killed left behind is part of it.
const START_WAIT: Duration = Duration::from_secs(60);

#[cfg(target_os = "macos")]
const BACKEND: BackendName = BackendName::Libkrun;
#[cfg(not(target_os = "macos"))]
const BACKEND: BackendName = BackendName::Docker;

/// The Sandcrab that is installed on this computer, with its state in `state_dir`.
pub(super) fn installed(state_dir: &Path) -> Result<SandcrabBuilder> {
    let install = SandcrabInstall::detect();
    install
        .crabd_path
        .as_ref()
        .context("Sandcrab is not installed")?;
    #[cfg(target_os = "macos")]
    let builder = install.libkrun();
    #[cfg(not(target_os = "macos"))]
    // The other transport is a socket file of the sandbox's user. An arm that runs as anyone else
    // could not open it, and in a long home folder its path would be too long.
    let builder = install.docker(state_dir, DockerTransport::Tcp);
    #[cfg(target_os = "macos")]
    let _ = state_dir;
    builder
}

/// Starts Sandcrab's server for this arm, or says in one sentence why there is none.
pub(super) async fn start(
    folder: &Path,
    backend: impl FnOnce(&Path) -> Result<SandcrabBuilder>,
) -> Result<Server, String> {
    let starting = async {
        let builder = backend(&state_dir(folder))?;
        let config = settings(folder);
        let socket = config.socket_path()?;
        create_folder(socket.parent().context("the socket has no folder")?)?;
        let server = Server::start(config, builder, Vec::new())
            .await
            .map_err(why_not)?;
        let templates = server.sandcrab().templates();
        templates
            .get(SANDBOX_TEMPLATE)
            .ok()
            .with_context(|| format!("Sandcrab has no template `{SANDBOX_TEMPLATE}`"))?;
        Ok(server)
    };
    let started = timeout(START_WAIT, starting).await;
    started
        .context("Sandcrab did not start in a minute")
        .flatten()
        .map_err(|why| {
            let why = printable(&format!("{why:#}"));
            format!(
                "This computer cannot run sandboxes: {why}. The arm looks again when it starts."
            )
        })
}

/// All that keeps a hub inside sandboxes. It can send Sandcrab's server any request, since the arm
/// passes the bytes on unread, so what must not happen on this computer is refused by these.
fn settings(folder: &Path) -> ServerConfig {
    ServerConfig {
        socket: Some(folder.join("run").join("sandcrab.sock")),
        backend: Some(BACKEND),
        // Its own: at its start the server removes what was left in the same one.
        state_dir: Some(state_dir(folder)),
        templates_dirs: SandcrabInstall::detect()
            .templates_dir
            .into_iter()
            .collect(),
        mount_roots: Vec::new(),
        allow_root_user: false,
        allow_sandbox_uids: vec![SANDBOX_USER],
        allow_sandbox_gids: vec![SANDBOX_USER],
        limits: LimitsConfig {
            max_sandboxes: MAX_SANDBOXES,
            max_vcpu: MAX_CPUS,
            max_memory_mb: MAX_MEMORY_MB,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn state_dir(folder: &Path) -> PathBuf {
    folder.join("sandcrab")
}

fn why_not(why: ServerError) -> Error {
    let docker_failed = matches!(
        &why,
        ServerError::Sandbox(SandboxError::Backend { backend, .. }) if backend == "docker"
    );
    let why = Error::from(why);
    if docker_failed {
        why.context("Docker is not running, or this user may not use it")
    } else {
        why
    }
}
