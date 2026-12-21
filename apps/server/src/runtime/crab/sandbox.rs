use std::os::unix::fs::MetadataExt;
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
    pub(super) checked: CheckedFolders,
}

impl SpaceSandboxSpawner {
    pub(super) fn new(sandcrab: Sandcrab, config: SandboxConfig) -> anyhow::Result<Self> {
        let checked = CheckedFolders::record(config.host_mounts.iter().map(|m| m.path.clone()))?;
        Ok(Self {
            sandcrab,
            config,
            checked,
        })
    }
}

#[async_trait]
impl SandboxSpawner for SpaceSandboxSpawner {
    async fn spawn(&self) -> Result<Sandbox, String> {
        let sandbox = self
            .sandcrab
            .spawn(self.config.clone())
            .await
            .map_err(|e| format!("failed to start the sandbox: {e}"))?;
        if let Err(err) = self.checked.unchanged() {
            let _ = sandbox.destroy().await;
            return Err(err);
        }
        if !self.config.forwards.is_empty() {
            sandbox
                .serve_forwards_with(|port| TcpStream::connect(("127.0.0.1", port)))
                .map_err(|e| format!("failed to serve the ports of the sandbox: {e}"))?;
        }
        Ok(sandbox)
    }
}

/// The folders of a turn as Polvo checked them. Sandcrab checks them again just before the
/// sandbox starts, but Docker opens them a moment later. On Linux, Sandcrab then checks that the
/// sandbox has the same folders. On macOS it cannot: Docker Desktop shows other inode numbers
/// inside. An agent that can write the parent of a folder could swap the folder for a link in
/// that moment. Checked again after the start, a swap that stays is caught; a swap that is undone
/// within that moment is not.
#[derive(Debug)]
pub struct CheckedFolders(Vec<(PathBuf, (u64, u64))>);

impl CheckedFolders {
    pub fn record(paths: impl IntoIterator<Item = PathBuf>) -> anyhow::Result<Self> {
        let mut folders = Vec::new();
        for path in paths {
            let identity = identity(&path)
                .ok_or_else(|| anyhow::anyhow!("a link replaced the folder {}", path.display()))?;
            folders.push((path, identity));
        }
        Ok(Self(folders))
    }

    /// Fails if a folder is no longer the one that was checked.
    pub fn unchanged(&self) -> Result<(), String> {
        for (path, before) in &self.0 {
            let same = std::fs::canonicalize(path).is_ok_and(|real| &real == path)
                && identity(path) == Some(*before);
            if !same {
                return Err(format!(
                    "the folder {} changed while the sandbox started, so the turn did not run",
                    path.display()
                ));
            }
        }
        Ok(())
    }
}

/// The device and inode of a folder that is not a link.
fn identity(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    meta.is_dir().then(|| (meta.dev(), meta.ino()))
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

#[cfg(test)]
mod tests {
    use super::CheckedFolders;

    #[test]
    fn a_folder_swapped_after_the_check_is_caught() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let (project, other) = (root.join("project"), root.join("other"));
        std::fs::create_dir(&project).unwrap();
        std::fs::create_dir(&other).unwrap();
        let folders = CheckedFolders::record([project.clone()]).unwrap();
        assert!(folders.unchanged().is_ok());

        // A link to another folder.
        std::fs::rename(&project, root.join("moved")).unwrap();
        std::os::unix::fs::symlink(&other, &project).unwrap();
        let err = folders.unchanged().unwrap_err();
        assert!(err.contains("changed while the sandbox started"), "{err}");

        // Another folder at the same path.
        std::fs::remove_file(&project).unwrap();
        std::fs::rename(&other, &project).unwrap();
        assert!(folders.unchanged().is_err());

        // The folder itself, back in place.
        std::fs::remove_dir(&project).unwrap();
        std::fs::rename(root.join("moved"), &project).unwrap();
        assert!(folders.unchanged().is_ok());
    }
}
