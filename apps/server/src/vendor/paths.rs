use std::path::{Path, PathBuf};

/// The Sandcrab template of every sandbox. It has Node, Python, Git and the usual tools.
pub const SANDBOX_TEMPLATE: &str = "ts-dev";
pub const GUEST_NODE: &str = "/usr/local/bin/node";
pub const GUEST_CLAUDE: &str = "/opt/polvo/bin/claude";
pub const GUEST_AGY: &str = "/opt/polvo/bin/agy";
pub const GUEST_ACP_ADAPTER: &str =
    "/opt/polvo/claude-agent-acp/node_modules/@agentclientprotocol/claude-agent-acp/dist/index.js";

pub const CLAUDE_CLI_VERSION: &str = "2.1.332";
pub const CLAUDE_ACP_VERSION: &str = "0.112.0";
pub const AGY_VERSION: &str = "1.6.1";

pub const GH_VERSION: &str = "2.108.0";
/// Where every sandbox sees `tools_root`.
pub const GUEST_TOOLS: &str = "/opt/polvo-tools";

#[derive(Debug, Clone)]
pub struct GuestPayload {
    pub root: PathBuf,
}

pub fn linux_arch() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "amd64",
        other => other,
    }
}

pub fn guest_image() -> String {
    format!("sandcrab/{SANDBOX_TEMPLATE}:0.1.0-{}", linux_arch())
}

/// What Polvo gives to the sandboxes of every harness.
pub fn tools_root(data_dir: &Path) -> PathBuf {
    data_dir.join("tools")
}

/// The folder in `tools_root` that holds the pinned `gh`.
pub fn gh_dir() -> String {
    format!("gh-{GH_VERSION}")
}

pub fn payload_root(data_dir: &Path) -> PathBuf {
    data_dir
        .join("vendors")
        .join(format!("linux-{}", linux_arch()))
}

pub fn payload_ready(data_dir: &Path) -> bool {
    let root = payload_root(data_dir);
    root.join("READY").is_file()
        && root.join("bin/claude").is_file()
        && root.join("bin/agy").is_file()
        && root
            .join(
                "claude-agent-acp/node_modules/@agentclientprotocol/claude-agent-acp/dist/index.js",
            )
            .is_file()
}
