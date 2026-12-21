use std::path::Path;

use anyhow::{Result, bail};

use crate::vendor::ensure_guest_payloads;

/// Install the programs of a harness and check that it is signed in.
pub async fn install_harness(data_dir: &Path, harness: &str) -> Result<()> {
    ensure_guest_payloads(data_dir).await?;
    require_guest_login(data_dir, harness)
}

fn require_guest_login(data_dir: &Path, harness: &str) -> Result<()> {
    let name = match harness {
        "claude" => "Claude Code",
        "antigravity" => "Antigravity",
        _ => return Ok(()),
    };
    if !crate::oauth::signed_in(harness, &data_dir.join("oauth").join(harness)) {
        bail!(
            "{name} is not signed in for the sandbox. Open Settings → Credentials and sign in to {name} again."
        );
    }
    Ok(())
}
