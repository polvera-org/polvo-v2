use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use sandcrab_agent::engine::SandboxSpawner;
use sandcrab_sdk::{
    HostMount, MountDelivery, MountMode, NetworkPolicy, Sandbox, SandboxConfig, Sandcrab,
};

#[derive(Debug, Clone)]
pub struct MountEntry {
    pub host_path: PathBuf,
    pub guest_path: PathBuf,
    pub mode: MountMode,
}

#[derive(Debug, Clone)]
pub struct SpaceSandboxSpawner {
    pub sandcrab: Arc<Sandcrab>,
    pub template: String,
    pub default_cwd: String,
    pub mounts: Vec<MountEntry>,
    pub network_policy: NetworkPolicy,
}

#[async_trait]
impl SandboxSpawner for SpaceSandboxSpawner {
    async fn spawn(&self) -> Result<Sandbox, String> {
        let mut cfg = SandboxConfig::from_template(&self.template)
            .ttl(None)
            .default_cwd(&self.default_cwd)
            .network(self.network_policy.clone());

        for entry in &self.mounts {
            let canon = std::fs::canonicalize(&entry.host_path).map_err(|e| {
                format!(
                    "failed to canonicalize mount path {}: {e}",
                    entry.host_path.display()
                )
            })?;
            cfg.host_mounts.push(HostMount {
                path: canon,
                guest_path: Some(entry.guest_path.clone()),
                mode: entry.mode,
                delivery: MountDelivery::Live,
                sync: None,
            });
        }

        self.sandcrab.spawn(cfg).await.map_err(|e| {
            format!(
                "failed to spawn sandbox from template `{}`: {e}",
                self.template
            )
        })
    }
}

/// Detect the static `crabd` binary from `SANDCRAB_CRABD` or `~/.sandcrab/dist/current/crabd`.
pub fn detect_crabd_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("SANDCRAB_CRABD") {
        let path = PathBuf::from(p);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let candidate = PathBuf::from(home).join(".sandcrab/dist/current/crabd");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Detect default Sandcrab template and template-pin directories under `$SANDCRAB_HOME` or `~/.sandcrab`.
pub fn detect_sandcrab_template_dirs() -> (Option<PathBuf>, Option<PathBuf>) {
    let base = std::env::var_os("SANDCRAB_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".sandcrab")));

    let Some(home) = base else {
        return (None, None);
    };

    let templates = home.join("templates");
    let pins = home.join("template-pins");

    (
        templates.is_dir().then_some(templates),
        pins.is_dir().then_some(pins),
    )
}

/// Check if a file path exists and is a regular file.
pub fn path_is_file(path: &Path) -> bool {
    path.is_file()
}
