use std::path::{Path, PathBuf};

pub const GUEST_NODE: &str = "/opt/polvo/bin/node";
pub const GUEST_CLAUDE: &str = "/opt/polvo/bin/claude";
pub const GUEST_AGY: &str = "/opt/polvo/bin/agy";
pub const GUEST_ACP_ADAPTER: &str =
    "/opt/polvo/claude-agent-acp/node_modules/@agentclientprotocol/claude-agent-acp/dist/index.js";

pub const CLAUDE_CLI_VERSION: &str = "2.1.332";
pub const CLAUDE_ACP_VERSION: &str = "0.112.0";
pub const NODE_VERSION: &str = "v22.24.0";
pub const AGY_VERSION: &str = "1.6.1";

#[derive(Debug, Clone)]
pub struct GuestPayload {
    pub root: PathBuf,
}

impl GuestPayload {
    pub fn bin_dir(&self) -> PathBuf {
        self.root.join("bin")
    }

    pub fn ready_marker(&self) -> PathBuf {
        self.root.join("READY")
    }
}

pub fn linux_arch() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "amd64",
        other => other,
    }
}

pub fn guest_image() -> String {
    format!("sandcrab/base:0.1.0-{}", linux_arch())
}

pub fn payload_root(data_dir: &Path) -> PathBuf {
    data_dir
        .join("vendors")
        .join(format!("linux-{}", linux_arch()))
}

pub fn payload_root_for(data_dir: &Path) -> PathBuf {
    payload_root(data_dir)
}

pub fn payload_ready(data_dir: &Path) -> bool {
    let root = payload_root(data_dir);
    root.join("READY").is_file()
        && root.join("node/bin/node").is_file()
        && root.join("bin/claude").is_file()
        && root.join("bin/agy").is_file()
        && root
            .join(
                "claude-agent-acp/node_modules/@agentclientprotocol/claude-agent-acp/dist/index.js",
            )
            .is_file()
}
