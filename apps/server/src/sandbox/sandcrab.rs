use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use sandcrab_agent::engine::SandboxSpawner;
use sandcrab_sdk::core::BoxedStream;
use sandcrab_sdk::docker::DockerTransport;
use sandcrab_sdk::{
    DockerConfig, HostMount, MountDelivery, MountPolicy, MountRoot, NetworkPolicy, ReapScope,
    ResourceOverrides, Sandbox, SandboxConfig, SandboxError, Sandcrab, SandcrabBuilder,
};
use tokio::io::duplex;
use tokio::net::TcpStream;
use tokio::sync::{Mutex, watch};
use tracing::warn;

use super::{AnsweredPort, SANDBOX_TEMPLATE, SandboxEnvironment};
use crate::config;

const START_AGAIN_AFTER: Duration = Duration::from_secs(5);
/// What Polvo and a program in the sandbox can have on its way on an answered port.
const ANSWERED_BUFFER: usize = 64 * 1024;
/// Names the variables and not what they hold: whoever asks for the health of the server reads it.
pub(crate) const NO_CRABD: &str = "crabd not found at $SANDCRAB_CRABD, \
    $SANDCRAB_HOME/dist/current/crabd or ~/.sandcrab/dist/current/crabd; install Sandcrab, or set \
    one of the two variables";

/// Starts a sandbox. Dropping `sandcrab` removes the sandboxes it started.
#[derive(Debug)]
pub struct SpaceSandboxSpawner {
    pub(super) sandcrab: Sandcrab,
    pub(super) config: SandboxConfig,
    answered: Option<AnsweredPort>,
    /// Held while a sandbox starts.
    starting: Mutex<()>,
    /// The signal of the turn that the sandbox is for. A turn tries a start that failed once
    /// more, unless it was stopped. Polvo's own jobs have no turn and no second try: whoever
    /// asked for one asks again, and an action must start in the time that its call has.
    turn: Option<watch::Receiver<bool>>,
}

impl SpaceSandboxSpawner {
    pub(crate) fn for_turn(mut self, cancel: &watch::Receiver<bool>) -> Self {
        self.turn = Some(cancel.clone());
        self
    }

    /// Ends every sandbox it started. `Ok` means that they are gone, also one that was still
    /// starting. Nothing may ask for a new one after this.
    pub(crate) async fn stop(&self) -> Result<()> {
        let _started = self.starting.lock().await;
        Ok(self.sandcrab.shutdown().await?)
    }
}

#[async_trait]
impl SandboxSpawner for SpaceSandboxSpawner {
    async fn spawn(&self) -> Result<Sandbox, String> {
        let _starting = self.starting.lock().await;
        let start = || self.sandcrab.spawn(self.config.clone());
        let started = match &self.turn {
            Some(cancel) => start_twice(start, cancel.clone()).await,
            None => start().await,
        };
        let sandbox = started.map_err(|e| format!("failed to start the sandbox: {e}"))?;
        if !self.config.forwards.is_empty() {
            sandbox
                .serve_forwards_with({
                    let answered = self.answered.clone();
                    move |port| connect(port, answered.clone())
                })
                .map_err(|e| format!("failed to serve the ports of the sandbox: {e}"))?;
        }
        Ok(sandbox)
    }
}

async fn connect(port: u16, answered: Option<AnsweredPort>) -> std::io::Result<BoxedStream> {
    if let Some(own) = answered.filter(|own| own.port == port) {
        let (ours, theirs) = duplex(ANSWERED_BUFFER);
        (own.answer)(ours);
        return Ok(Box::new(theirs));
    }
    Ok(Box::new(TcpStream::connect(("127.0.0.1", port)).await?))
}

/// Docker can miss its time limit when the disk is busy. Nothing has run in the sandbox yet, so it
/// can start again. A stop of the turn ends the wait, and nothing starts after it.
async fn start_twice<T, F>(
    start: impl Fn() -> F,
    mut cancel: watch::Receiver<bool>,
) -> Result<T, SandboxError>
where
    F: Future<Output = Result<T, SandboxError>>,
{
    let error = match start().await {
        Err(error @ (SandboxError::Backend { .. } | SandboxError::Unavailable(_))) => error,
        ended => return ended,
    };
    warn!(%error, "the sandbox did not start");
    let stop = cancel.wait_for(|stopped| *stopped);
    let stopped = tokio::time::timeout(START_AGAIN_AFTER, stop).await.is_ok();
    if stopped {
        return Err(error);
    }
    start().await
}

/// The variable goes first, as in Sandcrab's own program, then the releases that its installer put
/// in `homes`.
fn find_crabd(variable: Option<PathBuf>, homes: [Option<PathBuf>; 2]) -> Option<PathBuf> {
    let installed = homes.into_iter().flatten();
    let installed = installed.map(|home| home.join("dist/current/crabd"));
    (variable.into_iter().chain(installed)).find(|path| path.is_file())
}

/// The Sandcrab of this machine. Every sandbox of Polvo starts here.
#[derive(Debug, Clone, Default)]
pub struct SandcrabInstall {
    pub crabd_path: Option<PathBuf>,
    pub templates_dir: Option<PathBuf>,
    pub template_pins_dir: Option<PathBuf>,
}

impl SandcrabInstall {
    /// Finds it in `$SANDCRAB_CRABD` and `$SANDCRAB_HOME`, or in `~/.sandcrab`. [`NO_CRABD`] names
    /// the places of `crabd`.
    pub fn detect() -> Self {
        let user = std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".sandcrab"));
        let home = config::sandcrab_home().or_else(|| user.clone());
        let folder = |name| Some(home.as_ref()?.join(name)).filter(|dir| dir.is_dir());
        Self {
            crabd_path: find_crabd(config::sandcrab_crabd(), [home.clone(), user]),
            templates_dir: folder("templates"),
            template_pins_dir: folder("template-pins"),
        }
    }

    /// A Sandcrab on Docker that keeps its state in `state_dir`.
    pub(crate) fn docker(
        &self,
        state_dir: &Path,
        transport: DockerTransport,
    ) -> Result<SandcrabBuilder> {
        let crabd_path = self.crabd()?;
        let run_dir = state_dir.join("run");
        std::fs::create_dir_all(&run_dir)
            .with_context(|| format!("failed to create sandcrab run dir {}", run_dir.display()))?;
        let builder = Sandcrab::builder()
            .state_dir(state_dir)
            .docker(DockerConfig {
                crabd_path,
                state_dir: run_dir,
                transport,
                ..Default::default()
            });
        Ok(self.with_pins(builder))
    }

    /// A Sandcrab on libkrun, whose files are all in Sandcrab's own folder: the path of a VM's
    /// socket would be too long in ours.
    #[cfg(target_os = "macos")]
    pub(crate) fn libkrun(&self) -> Result<SandcrabBuilder> {
        let config = sandcrab_sdk::LibkrunConfig::from_env(self.crabd()?)?;
        Ok(self.with_pins(Sandcrab::builder().libkrun(config)))
    }

    fn crabd(&self) -> Result<PathBuf> {
        self.crabd_path.clone().context(NO_CRABD)
    }

    fn with_pins(&self, builder: SandcrabBuilder) -> SandcrabBuilder {
        match &self.template_pins_dir {
            Some(dir) => builder.template_pins_dir(dir),
            None => builder,
        }
    }

    /// A Sandcrab whose sandboxes can see `folders` and nothing else of the host.
    pub(crate) fn open(&self, data_dir: &Path, folders: Vec<MountRoot>) -> Result<Sandcrab> {
        let policy = MountPolicy::new(folders, Vec::new())
            .context("failed to allow the folders of the sandbox")?;
        let mut builder = self
            .docker(&data_dir.join("sandcrab"), DockerTransport::resolve())?
            .mount_policy(policy);
        if let Some(dir) = &self.templates_dir {
            builder = builder.templates_dir(dir);
        }
        builder.build().context("failed to build Sandcrab SDK")
    }

    pub(crate) fn spawner(
        &self,
        data_dir: &Path,
        env: &SandboxEnvironment,
    ) -> Result<SpaceSandboxSpawner> {
        let limits = config::sandbox_limits()?;
        let mut config = SandboxConfig::from_template(SANDBOX_TEMPLATE)
            .ttl(None)
            .default_cwd(&env.default_cwd)
            .network(if env.network {
                NetworkPolicy::Unrestricted
            } else {
                NetworkPolicy::Disabled
            })
            .resources(ResourceOverrides {
                vcpu: Some(limits.cpus),
                memory_mb: Some(u64::from(limits.memory_gb) * 1024),
                ..Default::default()
            })
            .tmp_exec(true);
        config.env = env.variables.clone();
        if let Some(port) = env.tools_port {
            config = config.forward(port);
        }
        if let Some(AnsweredPort { port, .. }) = &env.answered_port {
            config = config.forward(*port);
        }
        let mut folders = Vec::with_capacity(env.mounts.len());
        for mount in &env.mounts {
            let path = std::fs::canonicalize(&mount.host_path)
                .with_context(|| format!("failed to open folder {}", mount.host_path.display()))?;
            if path != mount.host_path {
                bail!("a link replaced the folder {}", mount.host_path.display());
            }
            folders.push(MountRoot {
                path: path.clone(),
                max_mode: mount.mode,
            });
            config.host_mounts.push(HostMount {
                path,
                guest_path: Some(mount.guest_path.clone()),
                mode: mount.mode,
                delivery: MountDelivery::Live,
                sync: None,
            });
        }
        Ok(SpaceSandboxSpawner {
            sandcrab: self.open(data_dir, folders)?,
            config,
            answered: env.answered_port.clone(),
            starting: Mutex::default(),
            turn: None,
        })
    }

    /// Removes the sandboxes that an earlier process of this data directory left behind.
    pub(crate) async fn remove_leftovers(&self, data_dir: &Path) -> Result<()> {
        let sandcrab = self.open(data_dir, Vec::new())?;
        sandcrab.reap_orphans(ReapScope::Owned).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::{START_AGAIN_AFTER, SandboxError, find_crabd, start_twice};
    use tokio::sync::watch;
    use tokio::time::Instant;

    #[test]
    fn crabd_is_the_one_of_the_variable_then_of_sandcrab_home_then_of_the_users_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let (home, user) = (tmp.path().join("home"), tmp.path().join("user"));
        let of = |folder: &std::path::Path| folder.join("dist/current/crabd");
        let variable = tmp.path().join("crabd");
        let find = || {
            let homes = [Some(home.clone()), Some(user.clone())];
            find_crabd(Some(variable.clone()), homes)
        };
        assert_eq!(find(), None);
        for path in [of(&user), of(&home), variable.clone()] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "").unwrap();
            assert_eq!(find(), Some(path));
        }
    }

    fn docker_is_down() -> SandboxError {
        SandboxError::Unavailable("Docker is down".to_string())
    }

    #[tokio::test(start_paused = true)]
    async fn a_start_that_failed_is_tried_once_more() {
        let (_turn, cancel) = watch::channel(false);
        let tries = Cell::new(0);
        let start = |works_at: u32| {
            tries.set(tries.get() + 1);
            let works = tries.get() == works_at;
            async move { works.then_some(()).ok_or_else(docker_is_down) }
        };
        assert!(start_twice(|| start(2), cancel.clone()).await.is_ok());
        assert_eq!(tries.replace(0), 2);
        assert!(start_twice(|| start(3), cancel.clone()).await.is_err());
        assert_eq!(tries.replace(0), 2);

        // A wrong configuration stays wrong.
        let wrong = || {
            tries.set(tries.get() + 1);
            async { Err::<(), _>(SandboxError::InvalidConfig("a bad name".to_string())) }
        };
        assert!(start_twice(wrong, cancel).await.is_err());
        assert_eq!(tries.get(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_stop_ends_the_wait_and_starts_nothing() {
        let (turn, cancel) = watch::channel(false);
        let tries = Cell::new(0);
        let start = || {
            tries.set(tries.get() + 1);
            async { Err::<(), _>(docker_is_down()) }
        };
        let began = Instant::now();
        let stop = async {
            tokio::time::sleep(START_AGAIN_AFTER / 5).await;
            turn.send_replace(true);
        };
        let (started, ()) = tokio::join!(start_twice(start, cancel), stop);
        assert!(started.is_err());
        assert_eq!((tries.get(), began.elapsed()), (1, START_AGAIN_AFTER / 5));
    }
}
