use std::collections::BTreeMap;
use std::path::PathBuf;

use sandcrab_sdk::MountMode;

pub(crate) const IMAGE_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";

#[derive(Debug, Clone)]
pub struct MountEntry {
    pub host_path: PathBuf,
    pub guest_path: PathBuf,
    pub mode: MountMode,
}

/// What a sandbox gets: its folders, variables and network.
#[derive(Debug, Clone)]
pub struct SandboxEnvironment {
    pub default_cwd: String,
    pub mounts: Vec<MountEntry>,
    pub variables: BTreeMap<String, String>,
    pub network: bool,
    /// A port on the host's 127.0.0.1 that the sandbox reaches as its own 127.0.0.1.
    pub tools_port: Option<u16>,
}

impl SandboxEnvironment {
    /// Nothing of the host, and the network if `network` is true.
    pub(crate) fn new(network: bool) -> Self {
        let mut env = Self {
            default_cwd: "/tmp".to_string(),
            mounts: Vec::new(),
            variables: BTreeMap::new(),
            network,
            tools_port: None,
        };
        env.set("HOME", "/tmp");
        env.set("PATH", IMAGE_PATH);
        env
    }

    /// Links on the way to the folder are followed now, and never again when the sandbox starts.
    pub fn mount(
        &mut self,
        host_path: impl Into<PathBuf>,
        guest_path: impl Into<PathBuf>,
        mode: MountMode,
    ) {
        let host_path = host_path.into();
        self.mounts.push(MountEntry {
            host_path: host_path.canonicalize().unwrap_or(host_path),
            guest_path: guest_path.into(),
            mode,
        });
    }

    pub fn set(&mut self, name: &str, value: impl Into<String>) {
        self.variables.insert(name.to_string(), value.into());
    }
}
