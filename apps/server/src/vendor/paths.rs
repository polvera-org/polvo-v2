use std::path::{Path, PathBuf};

pub const GUEST_NODE: &str = "/usr/local/bin/node";
pub const GUEST_CLAUDE: &str = "/opt/polvo/bin/claude";
pub const GUEST_AGY: &str = "/opt/polvo/bin/agy";
pub const GUEST_ACP_ADAPTER: &str =
    "/opt/polvo/claude-agent-acp/node_modules/@agentclientprotocol/claude-agent-acp/dist/index.js";

pub const CLAUDE_CLI_VERSION: &str = "2.1.356";
pub const CLAUDE_ACP_VERSION: &str = "0.119.2";
pub const AGY_VERSION: &str = "1.6.1";

pub const GH_VERSION: &str = "2.108.0";
/// Where every sandbox sees `tools_root`.
pub const GUEST_TOOLS: &str = "/opt/polvo-tools";

pub fn linux_arch() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "amd64",
        other => other,
    }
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

/// What the file `READY` of a finished install says. Another text is an install of other versions.
pub fn ready_text() -> String {
    format!("claude={CLAUDE_CLI_VERSION}\nacp={CLAUDE_ACP_VERSION}\nagy={AGY_VERSION}\n")
}

pub fn payload_ready(data_dir: &Path) -> bool {
    let root = payload_root(data_dir);
    std::fs::read_to_string(root.join("READY")).is_ok_and(|text| text == ready_text())
        && root.join("bin/claude").is_file()
        && root.join("bin/agy").is_file()
        && root
            .join(
                "claude-agent-acp/node_modules/@agentclientprotocol/claude-agent-acp/dist/index.js",
            )
            .is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_install_of_other_versions_is_not_ready() {
        let data = tempfile::TempDir::new().unwrap();
        let root = payload_root(data.path());
        let adapter =
            "claude-agent-acp/node_modules/@agentclientprotocol/claude-agent-acp/dist/index.js";
        for file in ["bin/claude", "bin/agy", adapter] {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        assert!(!payload_ready(data.path()));
        let older = "claude=2.1.332\nacp=0.112.0\nagy=1.6.1\n";
        std::fs::write(root.join("READY"), older).unwrap();
        assert!(!payload_ready(data.path()));
        std::fs::write(root.join("READY"), ready_text()).unwrap();
        assert!(payload_ready(data.path()));
    }
}
