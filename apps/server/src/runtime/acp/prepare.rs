use std::path::Path;

use anyhow::{Result, bail};

use crate::chat_folders::create_claude_folder;
use crate::oauth::{ClaudeToken, claude_token};
use crate::runtime::crab::TurnEnvironment;
use crate::vendor::{add_harness, add_harness_in, ensure_guest_payloads};

/// Install the programs of a harness and check that it is signed in.
pub async fn install_harness(data_dir: &Path, harness: &str) -> Result<()> {
    ensure_guest_payloads(data_dir).await?;
    require_guest_login(data_dir, harness)
}

/// Adds the harness to the sandbox of a turn. In a chat with a message from outside, Claude Code
/// keeps its sessions and settings in a folder of the chat. The sign-in is not there, so the turn
/// runs with the token that this returns.
pub async fn add_harness_of_turn(
    data_dir: &Path,
    harness: &str,
    env: &mut TurnEnvironment,
) -> Result<Option<ClaudeToken>> {
    let Some(chat) = env.outside_chat.as_ref().filter(|_| harness == "claude") else {
        add_harness(data_dir, harness, &mut env.sandbox)?;
        return Ok(None);
    };
    let token = claude_token(data_dir).await?;
    let folder = create_claude_folder(data_dir, chat)?;
    add_harness_in(data_dir, harness, &folder, &mut env.sandbox)?;
    Ok(Some(token))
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
