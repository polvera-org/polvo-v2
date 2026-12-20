use std::path::{Path, PathBuf};

use async_trait::async_trait;
use sandcrab_agent::engine::SandboxSpawner;
use sandcrab_sdk::{Sandbox, SandboxConfig, Sandcrab};
use tokio::net::TcpStream;

/// Starts the sandbox of one turn. Dropping `sandcrab` removes the sandboxes it started.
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
