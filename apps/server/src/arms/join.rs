use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use reqwest::redirect;
use serde::{Deserialize, Serialize};

use crate::auth::write_secret_file;
use crate::config::{ArmConfig, default_arm_dir, is_loopback};
use crate::types::{ApiErrorEnvelope, JoinRequest, JoinResponse};

const HUB_FILE: &str = "hub.json";
/// The arm's own folder in a `--data-dir`, which can hold other things and keeps its mode.
const ARM_FOLDER: &str = "polvo-arm";

/// The hub this computer belongs to. No `Debug`: the token is a secret.
#[derive(Serialize, Deserialize)]
struct SavedHub {
    hub: String,
    token: String,
}

/// What `polvo arm` does: joins a hub when it gets a code, and else says which hub it joined.
pub async fn run_arm(config: ArmConfig) -> Result<()> {
    let folder = match config.data_dir {
        Some(parent) => parent.join(ARM_FOLDER),
        None => default_arm_dir()?,
    };
    let file = folder.join(HUB_FILE);
    let (Some(hub), Some(code)) = (config.hub, config.code) else {
        let Some(saved) = read_hub(&file)? else {
            bail!(
                "This computer has not joined a hub. Make a code on the hub, then run: polvo arm --hub <address> --code <code>"
            );
        };
        println!("This computer is an arm of the hub at {}", saved.hub);
        return Ok(());
    };

    let on_this_computer = is_loopback(&hub);
    let hub = hub.origin().ascii_serialization();
    let name = config.name.map_or_else(computer_name, Ok)?;
    // Before the code is used: a token that cannot be saved is lost.
    create_folder(&folder)?;
    let token = trade_code(&hub, on_this_computer, code, name).await?;
    let saved = serde_json::to_string_pretty(&SavedHub {
        hub: hub.clone(),
        token,
    })?;
    write_secret_file(&file, &saved)?;
    println!("Joined. This computer is now an arm of the hub at {hub}");
    Ok(())
}

fn read_hub(file: &Path) -> Result<Option<SavedHub>> {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Err(err) => {
            return Err(err).with_context(|| format!("failed to read {}", file.display()));
        }
    };
    match serde_json::from_str(&text) {
        Ok(saved) => Ok(Some(saved)),
        // The error can hold a part of the token.
        Err(_) => bail!(
            "{} is damaged. Join again with a new code from the hub.",
            file.display()
        ),
    }
}

fn create_folder(folder: &Path) -> Result<()> {
    let failed = || format!("failed to prepare the folder {}", folder.display());
    let mut create = fs::DirBuilder::new();
    create.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        create.mode(0o700);
    }
    create.create(folder).with_context(failed)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // The mode above applies only to a new folder.
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700)).with_context(failed)?;
    }
    Ok(())
}

/// The first part of the computer's name in its network, such as `studio` of `studio.local`.
fn computer_name() -> Result<String> {
    let output = Command::new("uname").arg("-n").output();
    let output = output.context("could not read this computer's name; give one with --name")?;
    let name = String::from_utf8_lossy(&output.stdout);
    Ok(name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim()
        .to_string())
}

/// Gives the hub the code and returns the arm's token.
async fn trade_code(
    hub: &str,
    on_this_computer: bool,
    code: String,
    name: String,
) -> Result<String> {
    let mut client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        // The code goes to the address the owner typed and to no other.
        .redirect(redirect::Policy::none());
    if on_this_computer {
        // A proxy would read the code. Any other hub has https, and there a proxy only passes on
        // what it cannot read; some networks have no other way out.
        client = client.no_proxy();
    }
    let response = client
        .build()?
        .post(format!("{hub}/api/v1/arms/join"))
        .json(&JoinRequest { code, name })
        .send()
        .await
        .with_context(|| format!("could not reach the hub at {hub}"))?;
    let status = response.status();
    if status.is_success() {
        if let Ok(joined) = response.json::<JoinResponse>().await {
            return Ok(joined.token);
        }
    } else if let Ok(refusal) = response.json::<ApiErrorEnvelope>().await {
        bail!(refusal.error.message);
    }
    bail!("{hub} did not answer as a hub does (status {status}). Check the address.")
}
