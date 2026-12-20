use std::path::Path;
use std::process::Stdio;

use anyhow::{Context, Result, bail};
use tokio::process::Command;
use tokio::sync::Mutex;

use super::paths::{
    AGY_VERSION, CLAUDE_ACP_VERSION, CLAUDE_CLI_VERSION, GuestPayload, guest_image, payload_ready,
    payload_root,
};

const INSTALL_SCRIPT: &str = r#"
set -euo pipefail
ARCH=$(uname -m)
case "$ARCH" in
  aarch64) AGY_ARCH=linux_arm64 ;;
  x86_64) AGY_ARCH=linux_amd64 ;;
  *) echo "unsupported guest arch $ARCH" >&2; exit 1 ;;
esac
mkdir -p /opt/polvo/bin /opt/polvo/tmp /opt/polvo/home
cd /opt/polvo/tmp
export HOME=/opt/polvo/home
npm install --prefix /opt/polvo/claude-agent-acp --omit=optional --no-audit --no-fund \
  "@agentclientprotocol/claude-agent-acp@${CLAUDE_ACP_VERSION}"
curl -fsSL https://claude.ai/install.sh | bash -s "${CLAUDE_CLI_VERSION}"
CLAUDE_BIN=$(find /opt/polvo/home/.local -name claude | head -n 1)
test -n "$CLAUDE_BIN"
CLAUDE_REAL=$(readlink -f "$CLAUDE_BIN")
test -f "$CLAUDE_REAL"
cp "$CLAUDE_REAL" /opt/polvo/bin/claude
chmod 755 /opt/polvo/bin/claude
MANIFEST=$(curl -fsSL "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/${AGY_ARCH}.json")
AGY_URL=$(printf '%s' "$MANIFEST" | sed -n 's/.*"url"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)
AGY_SHA=$(printf '%s' "$MANIFEST" | sed -n 's/.*"sha512"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)
test -n "$AGY_URL"
curl -fsSL "$AGY_URL" -o agy.tgz
if [ -n "$AGY_SHA" ]; then
  echo "$AGY_SHA  agy.tgz" | sha512sum -c -
fi
mkdir -p /opt/polvo/tmp/agy
tar -xzf agy.tgz -C /opt/polvo/tmp/agy
AGY_BIN=$(find /opt/polvo/tmp/agy -type f \( -name agy -o -name antigravity \) | head -n 1)
test -n "$AGY_BIN"
AGY_REAL=$(readlink -f "$AGY_BIN")
test -f "$AGY_REAL"
cp "$AGY_REAL" /opt/polvo/bin/agy
chmod 755 /opt/polvo/bin/agy
/opt/polvo/bin/claude --version >/opt/polvo/claude.version
/opt/polvo/bin/agy --version >/opt/polvo/agy.version || true
printf 'claude=%s\nacp=%s\nagy=%s\n' "${CLAUDE_CLI_VERSION}" "${CLAUDE_ACP_VERSION}" "${AGY_VERSION}" > /opt/polvo/READY
rm -rf /opt/polvo/tmp /opt/polvo/home
"#;

/// Two first turns can start at once. The second waits and finds the install of the first.
static INSTALLING: Mutex<()> = Mutex::const_new(());

pub async fn ensure_guest_payloads(data_dir: &Path) -> Result<GuestPayload> {
    let root = payload_root(data_dir);
    let _installing = INSTALLING.lock().await;
    if payload_ready(data_dir) {
        return Ok(GuestPayload { root });
    }
    std::fs::create_dir_all(&root)
        .with_context(|| format!("failed to create vendor payload dir {}", root.display()))?;
    run_install(&root).await?;
    if !payload_ready(data_dir) {
        bail!(
            "guest vendor install finished without the pinned Claude, adapter, and Antigravity binaries"
        );
    }
    Ok(GuestPayload { root })
}

async fn run_install(root: &Path) -> Result<()> {
    let image = guest_image();
    let mount = format!("{}:/opt/polvo", root.display());
    let script = INSTALL_SCRIPT
        .replace("${CLAUDE_ACP_VERSION}", CLAUDE_ACP_VERSION)
        .replace("${CLAUDE_CLI_VERSION}", CLAUDE_CLI_VERSION)
        .replace("${AGY_VERSION}", AGY_VERSION);
    let output = Command::new("docker")
        .args([
            "run",
            "--rm",
            "--network=bridge",
            "-v",
            &mount,
            &image,
            "bash",
            "-lc",
            &script,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .context("failed to start guest vendor install")?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let clipped: String = err
            .chars()
            .rev()
            .take(400)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        bail!("guest vendor install failed: {clipped}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::paths::{guest_image, linux_arch};

    #[test]
    fn guest_image_matches_host_arch() {
        let image = guest_image();
        assert!(image.starts_with("sandcrab/ts-dev:0.1.0-"));
        assert!(image.ends_with(linux_arch()));
    }
}
