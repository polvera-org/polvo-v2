use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use sandcrab_agent::engine::SandboxSpawner;
use sandcrab_sdk::{
    DockerConfig, HostMount, LibkrunConfig, MountDelivery, MountPolicy, MountRoot, NetworkPolicy,
    ReapScope, ResourceOverrides, Sandbox, SandboxConfig, Sandcrab,
};
use tokio::net::TcpStream;

use super::{SANDBOX_TEMPLATE, SandboxEnvironment};

const MEMORY_MB: u64 = 4096;
const NO_CRABD: &str =
    "crabd binary not found; set SANDCRAB_CRABD or install ~/.sandcrab/dist/current/crabd";

/// Starts a sandbox. Dropping `sandcrab` removes the sandboxes it started.
#[derive(Debug)]
pub struct SpaceSandboxSpawner {
    pub(super) sandcrab: Sandcrab,
    pub(super) config: SandboxConfig,
}

#[async_trait]
impl SandboxSpawner for SpaceSandboxSpawner {
    async fn spawn(&self) -> Result<Sandbox, String> {
        let sandbox = self
            .sandcrab
            .spawn(self.config.clone())
            .await
            .map_err(|e| format!("failed to start the sandbox: {e}"))?;
        if !self.config.forwards.is_empty() {
            sandbox
                .serve_forwards_with(|port| TcpStream::connect(("127.0.0.1", port)))
                .map_err(|e| format!("failed to serve the ports of the sandbox: {e}"))?;
        }
        Ok(sandbox)
    }
}

/// The Sandcrab of this machine. Every sandbox of Polvo starts here.
#[derive(Debug, Clone, Default)]
pub struct SandcrabInstall {
    pub crabd_path: Option<PathBuf>,
    pub templates_dir: Option<PathBuf>,
    pub template_pins_dir: Option<PathBuf>,
}

impl SandcrabInstall {
    /// Finds it in `$SANDCRAB_CRABD` and `$SANDCRAB_HOME`, or in `~/.sandcrab`.
    pub fn detect() -> Self {
        let user = std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".sandcrab"));
        let home = std::env::var_os("SANDCRAB_HOME")
            .map(PathBuf::from)
            .or_else(|| user.clone());
        let folder = |name| Some(home.as_ref()?.join(name)).filter(|dir| dir.is_dir());
        let crabd_path = [
            std::env::var_os("SANDCRAB_CRABD").map(PathBuf::from),
            user.map(|user| user.join("dist/current/crabd")),
        ]
        .into_iter()
        .flatten()
        .find(|path| path.is_file());
        Self {
            crabd_path,
            templates_dir: folder("templates"),
            template_pins_dir: folder("template-pins"),
        }
    }

    /// A Sandcrab whose sandboxes can see `folders` and nothing else of the host.
    pub(crate) fn open(&self, data_dir: &Path, folders: Vec<MountRoot>) -> Result<Sandcrab> {
        let crabd = self.crabd_path.clone().context(NO_CRABD)?;
        let state_dir = data_dir.join("sandcrab");
        let run_dir = state_dir.join("run");
        std::fs::create_dir_all(&run_dir)
            .with_context(|| format!("failed to create sandcrab run dir {}", run_dir.display()))?;
        let builder = Sandcrab::builder().state_dir(state_dir);
        let mut builder = match Backend::from_env()? {
            Backend::Docker => builder.docker(DockerConfig {
                crabd_path: crabd,
                state_dir: run_dir,
                ..Default::default()
            }),
            Backend::Libkrun => builder.libkrun(LibkrunConfig::from_env(crabd)?),
        }
        .mount_policy(
            MountPolicy::new(folders, Vec::new())
                .context("failed to allow the folders of the sandbox")?,
        );
        if let Some(dir) = &self.templates_dir {
            builder = builder.templates_dir(dir);
        }
        if let Some(dir) = &self.template_pins_dir {
            builder = builder.template_pins_dir(dir);
        }
        builder.build().context("failed to build Sandcrab SDK")
    }

    pub(crate) fn spawner(
        &self,
        data_dir: &Path,
        env: &SandboxEnvironment,
    ) -> Result<SpaceSandboxSpawner> {
        let mut config = SandboxConfig::from_template(SANDBOX_TEMPLATE)
            .ttl(None)
            .default_cwd(&env.default_cwd)
            .network(if env.network {
                NetworkPolicy::Unrestricted
            } else {
                NetworkPolicy::Disabled
            })
            .resources(ResourceOverrides {
                memory_mb: Some(MEMORY_MB),
                ..Default::default()
            })
            .tmp_exec(true);
        config.env = env.variables.clone();
        if let Some(port) = env.tools_port {
            config = config.forward(port);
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
        })
    }

    /// Removes the sandboxes that an earlier process of this data directory left behind.
    pub(crate) async fn remove_leftovers(&self, data_dir: &Path) -> Result<()> {
        // With libkrun, opening removes them.
        let sandcrab = self.open(data_dir, Vec::new())?;
        if Backend::from_env()? == Backend::Docker {
            sandcrab.reap_orphans(ReapScope::Owned).await?;
        }
        Ok(())
    }
}

/// What runs the sandboxes: Sandcrab's own setting, `SANDCRAB_BACKEND`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Backend {
    Docker,
    Libkrun,
}

impl Backend {
    pub(crate) fn from_env() -> Result<Self> {
        match std::env::var("SANDCRAB_BACKEND").unwrap_or_default().trim() {
            "" | "docker" => Ok(Self::Docker),
            "libkrun" => Ok(Self::Libkrun),
            other => bail!("SANDCRAB_BACKEND is {other}, and Polvo runs on docker or libkrun"),
        }
    }
}
