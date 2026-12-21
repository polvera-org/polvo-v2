use std::path::Path;
use std::process::Stdio;

use anyhow::{Context, Result, bail};
use tokio::process::Command;
use tokio::sync::Mutex;

use super::Container;
use super::paths::{
    AGY_VERSION, CLAUDE_ACP_VERSION, CLAUDE_CLI_VERSION, GH_VERSION, GUEST_TOOLS, gh_dir,
    guest_image, payload_ready, payload_root, tools_root,
};

const INSTALL_SCRIPT: &str = r#"
set -euo pipefail
trap 'echo "failed: $BASH_COMMAND" >&2' ERR
ARCH=$(uname -m)
case "$ARCH" in
  aarch64) AGY_ARCH=linux_arm64 ;;
  x86_64) AGY_ARCH=linux_amd64 ;;
  *) echo "unsupported guest arch $ARCH" >&2; exit 1 ;;
esac
# A failed install leaves its work behind; start again from nothing.
rm -rf /opt/polvo/tmp /opt/polvo/home
mkdir -p /opt/polvo/bin /opt/polvo/tmp /opt/polvo/home
cd /opt/polvo/tmp
export HOME=/opt/polvo/home
npm install --prefix /opt/polvo/claude-agent-acp --omit=optional --no-audit --no-fund \
  "@agentclientprotocol/claude-agent-acp@${CLAUDE_ACP_VERSION}"
curl -fsSL https://claude.ai/install.sh | bash -s "${CLAUDE_CLI_VERSION}"
# The installer also makes a folder named claude (~/.local/state/claude).
CLAUDE_BIN=$(find /opt/polvo/home/.local -name claude \( -type f -o -type l \) | head -n 1)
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

const GH_INSTALL_SCRIPT: &str = r#"
set -euo pipefail
case "$(uname -m)" in
  aarch64) ARCH=arm64; SHA=46bb1b078dc84ce817b6a14dc1eeb3e1d7c7e6c16f61a84b73ed8a2f4466df02 ;;
  x86_64) ARCH=amd64; SHA=09e70fd99387e52be0194131aafbac111d3404970ccc0a936f77654bba5f691e ;;
  *) echo "unsupported guest arch $(uname -m)" >&2; exit 1 ;;
esac
NAME="gh_${GH_VERSION}_linux_${ARCH}"
TMP=$(mktemp -d /opt/polvo-tools/.gh-XXXXXX)
trap 'rm -rf "$TMP"' EXIT
cd "$TMP"
curl -fsSL --connect-timeout 10 --max-time 120 -o gh.tgz \
  "https://github.com/cli/cli/releases/download/v${GH_VERSION}/$NAME.tar.gz"
echo "$SHA  gh.tgz" | sha256sum -c - >/dev/null
tar -xzf gh.tgz
chmod 755 "$NAME/bin" "$NAME/bin/gh"
mv "$NAME/bin" "/opt/polvo-tools/gh-${GH_VERSION}"
"#;

/// Install the pinned gh under `tools_root`, once.
pub async fn ensure_gh(data_dir: &Path) -> Result<()> {
    static INSTALLING: Mutex<()> = Mutex::const_new(());
    let _installing = INSTALLING.lock().await;
    let root = tools_root(data_dir);
    if root.join(gh_dir()).join("gh").is_file() {
        return Ok(());
    }
    std::fs::create_dir_all(&root)?;
    let script = GH_INSTALL_SCRIPT.replace("${GH_VERSION}", GH_VERSION);
    run_install(&root, GUEST_TOOLS, &script).await
}

pub async fn ensure_guest_payloads(data_dir: &Path) -> Result<()> {
    let root = payload_root(data_dir);
    // Two first turns can start at once. The second waits and finds the install of the first.
    static INSTALLING: Mutex<()> = Mutex::const_new(());
    let _installing = INSTALLING.lock().await;
    if payload_ready(data_dir) {
        return Ok(());
    }
    std::fs::create_dir_all(&root)
        .with_context(|| format!("failed to create vendor payload dir {}", root.display()))?;
    let script = INSTALL_SCRIPT
        .replace("${CLAUDE_ACP_VERSION}", CLAUDE_ACP_VERSION)
        .replace("${CLAUDE_CLI_VERSION}", CLAUDE_CLI_VERSION)
        .replace("${AGY_VERSION}", AGY_VERSION);
    run_install(&root, "/opt/polvo", &script).await?;
    if !payload_ready(data_dir) {
        bail!(
            "guest vendor install finished without the pinned Claude, adapter, and Antigravity binaries"
        );
    }
    Ok(())
}

/// Run a script in the sandbox image, with one folder of the host to write to.
async fn run_install(root: &Path, guest_root: &str, script: &str) -> Result<()> {
    let image = guest_image();
    let mount = format!("{}:{guest_root}", root.display());
    // Dropped with this future when the caller's time limit hits.
    let container = Container::new("install");
    let output = Command::new("docker")
        .args([
            "run",
            "--rm",
            "--name",
            container.name(),
            "--network=bridge",
            "-v",
            &mount,
            &image,
            "bash",
            "-lc",
            script,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await
        .context("failed to start the install container")?;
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
        bail!("install failed: {clipped}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::paths::{guest_image, linux_arch};

    #[test]
    fn guest_image_matches_host_arch() {
        let image = guest_image();
        assert!(image.starts_with("sandcrab/general:0.1.0-"));
        assert!(image.ends_with(linux_arch()));
    }
}
