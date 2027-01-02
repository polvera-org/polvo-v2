use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Error, Result, bail};
use sandcrab_sdk::core::{ImageArch, effective_pin};
#[cfg(not(target_os = "macos"))]
use sandcrab_sdk::docker::DockerTransport;
use sandcrab_sdk::{BackendKind, PinStatus, SandboxError, Sandcrab, SandcrabBuilder};
use sandcrab_server::{BackendName, LimitsConfig, Server, ServerConfig, ServerError};
use tokio::process::Command;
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
/// The most characters of a reason. The hub cuts the whole sentence at 500, and its end says what
/// happens next.
const LONGEST_REASON: usize = 400;
const NO_IMAGE: &str = "the image of the sandboxes is missing or is not the one that was built \
    here. Build it with `\"${SANDCRAB_HOME:-$HOME/.sandcrab}/dist/current/templates/build.sh\" \
    base ts-dev general`";
const NO_MKE2FS: &str = "the arm does not find `mke2fs`, which makes the disks of the sandboxes. \
    Run `brew install e2fsprogs` if you have not, then install the arm's service again: the service \
    looks in Homebrew's folder, and an arm started by hand may not";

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

/// Starts Sandcrab's server for this arm, or says why no workbench can be opened here.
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
        can_make_sandboxes(server.sandcrab()).await?;
        Ok(server)
    };
    let started = timeout(START_WAIT, starting).await;
    started
        .context("Sandcrab did not start in a minute")
        .flatten()
        .map_err(|why| {
            let why = printable(&format!("{why:#}"));
            let why: String = why.chars().take(LONGEST_REASON).collect();
            format!(
                "This computer cannot run sandboxes: {why}. The arm looks again when it starts."
            )
        })
}

/// Sandcrab starts without these and would refuse each sandbox.
async fn can_make_sandboxes(sandcrab: &Sandcrab) -> Result<()> {
    let template = sandcrab
        .templates()
        .get(SANDBOX_TEMPLATE)
        .ok()
        .with_context(|| format!("Sandcrab has no template `{SANDBOX_TEMPLATE}`"))?;
    if sandcrab.docker_backend().is_some() {
        return match sandcrab.verify_template(SANDBOX_TEMPLATE).await {
            Ok(PinStatus::Verified { .. }) => Ok(()),
            Ok(PinStatus::Unpinned { .. })
            | Err(SandboxError::NotFound { .. } | SandboxError::DigestMismatch { .. }) => {
                bail!(NO_IMAGE)
            }
            Err(why) => Err(why.into()),
        };
    }
    if sandcrab.backend_kind() == BackendKind::Libkrun {
        // Docker, which built the image, need not run here. The pin says that it was built.
        let pins = sandcrab.manager().pin_store();
        effective_pin(pins.as_ref(), &template.manifest, ImageArch::host())?.context(NO_IMAGE)?;
        let mut mke2fs = Command::new("mke2fs");
        // `start` stops waiting after a while, and a program that hangs must not stay behind.
        let mke2fs = mke2fs.arg("-V").kill_on_drop(true).output().await;
        mke2fs.ok().context(NO_MKE2FS)?;
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use sandcrab_core::testing::FakeBackend;
    use sandcrab_sdk::PinStore;

    use super::*;

    /// As on a Mac, where Docker need not run.
    #[tokio::test]
    async fn on_libkrun_an_arm_needs_the_pin_of_the_image_and_mke2fs() {
        let folder = tempfile::TempDir::new().unwrap();
        let template = folder.path().join("templates").join(SANDBOX_TEMPLATE);
        std::fs::create_dir_all(&template).unwrap();
        let manifest = "[template]\nname = \"general\"\nversion = \"0.1.0\"\nimage = \"general\"\n";
        std::fs::write(template.join("sandcrab.toml"), manifest).unwrap();
        std::fs::write(template.join("Dockerfile"), "FROM scratch\n").unwrap();
        let pins = folder.path().join("pins");
        let mut backend = FakeBackend::shared_kernel();
        backend.kind = BackendKind::Libkrun;
        let sandcrab = Sandcrab::builder()
            .backend(backend)
            .state_dir(folder.path().join("state"))
            .templates_dir(folder.path().join("templates"))
            .template_pins_dir(&pins)
            .build()
            .unwrap();
        let missing = async || {
            let checked = can_make_sandboxes(&sandcrab).await;
            checked.err().map(|why| why.to_string())
        };
        assert_eq!(missing().await.as_deref(), Some(NO_IMAGE));

        let template = sandcrab.templates().get(SANDBOX_TEMPLATE).unwrap();
        let (arch, image) = (
            ImageArch::host().unwrap(),
            format!("sha256:{}", "a".repeat(64)),
        );
        let pinned = PinStore::open(pins).adopt(&template.manifest, arch, &image);
        pinned.unwrap();
        // GitHub's computers have it, and a sandbox of Polvo may not.
        let has_mke2fs = Command::new("mke2fs").arg("-V").output().await.is_ok();
        let wanted = (!has_mke2fs).then_some(NO_MKE2FS);
        assert_eq!(missing().await.as_deref(), wanted);
    }
}
