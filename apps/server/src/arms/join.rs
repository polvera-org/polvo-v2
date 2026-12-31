use std::fs;
use std::future::pending;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Error, Result, anyhow, bail};
use reqwest::{Client, Response, StatusCode, redirect};
use sandcrab_sdk::SandcrabBuilder;
use serde::{Deserialize, Serialize};
use tokio::signal::ctrl_c;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::oneshot;
use tokio::time::sleep;

use super::connect::stay_connected;
use super::update::SelfUpdate;
use super::{VERSION, sandcrab};
use crate::auth::write_secret_file;
use crate::config::{ArmConfig, default_arm_dir, is_loopback, parse_hub_url};
use crate::types::{ApiErrorEnvelope, ArmName, JoinRequest, JoinResponse};

const HUB_FILE: &str = "hub.json";
/// The arm's own folder in a `--data-dir`, which can hold other things and keeps its mode.
const ARM_FOLDER: &str = "polvo-arm";
/// A hub makes tokens of 64 characters. The rest is room for a later one that makes longer ones.
const LONGEST_TOKEN: usize = 256;

/// The hub this computer belongs to. No `Debug`: the token is a secret.
#[derive(Serialize, Deserialize)]
pub(super) struct SavedHub {
    pub hub: String,
    pub token: String,
}

/// How `polvo arm` ended, when nothing is wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArmEnd {
    /// It was told to.
    Stopped,
    /// Another version is in the place of this program, and its service must start that.
    StartAgain,
}

/// How long the sandboxes have to end when the arm does.
const LAST_WAIT: Duration = Duration::from_secs(60);

/// What `polvo arm` does: joins a hub when it gets a code, and stays connected to the hub it joined.
pub async fn run_arm(config: ArmConfig) -> Result<ArmEnd> {
    run_arm_as(config, VERSION, sandcrab::installed).await
}

/// The same, naming `version` to the hub and with sandboxes of `backend`, which gets the folder for
/// their state. Only a test gives others than its own: two processes of one build cannot differ, and
/// a pull request is checked without Docker.
pub async fn run_arm_as(
    config: ArmConfig,
    version: &str,
    backend: impl FnOnce(&Path) -> Result<SandcrabBuilder>,
) -> Result<ArmEnd> {
    let file = hub_file(config.data_dir.clone())?;
    let folder = file.parent().context("the arm has no folder")?;
    // First: a new version that ends before the hub answers must still go back.
    let update = SelfUpdate::at_start(folder, version);
    if update.starts_too_often() && update.goes_back() {
        return Ok(ArmEnd::StartAgain);
    }
    match connected_arm(config, &file, version, backend, &update).await {
        Err(why) if update.goes_back() => {
            println!("What stopped it: {why:#}");
            Ok(ArmEnd::StartAgain)
        }
        ended => ended,
    }
}

async fn connected_arm(
    config: ArmConfig,
    file: &Path,
    version: &str,
    backend: impl FnOnce(&Path) -> Result<SandcrabBuilder>,
    update: &SelfUpdate,
) -> Result<ArmEnd> {
    let saved = join_or_read(config, file).await?;
    let folder = file.parent().context("the arm has no folder")?;
    // First, so that the arm can answer for its Sandcrab as soon as it is online.
    let server = sandcrab::start(folder, backend).await;
    let socket = match &server {
        Ok(server) => {
            println!("Sandcrab is ready: the hub can open sandboxes on this computer.");
            Ok(server.socket_path().to_path_buf())
        }
        Err(why) => {
            println!("{why}");
            Err(why.clone())
        }
    };
    let (stop, stopped) = oneshot::channel::<()>();
    let serving = server.ok().map(|server| {
        // It ends every sandbox when `stop` is gone, however this function ends.
        tokio::spawn(server.run(async { _ = stopped.await }))
    });
    let ended = tokio::select! {
        ended = stay_connected(&saved, version, &socket, update) => ended,
        () = update.gone_back() => Ok(ArmEnd::StartAgain),
        () = told_to_stop() => Ok(ArmEnd::Stopped),
    };
    drop(stop);
    if let Some(serving) = serving {
        tokio::select! {
            served = serving => if let Err(why) = served? {
                eprintln!("Some sandboxes may be left. The next start removes them. Cause: {why}");
            },
            // Asked twice, it does not wait for them.
            () = told_to_stop() => {}
            // An update must not hang on them. The next start removes them.
            () = sleep(LAST_WAIT) => {}
        }
    }
    ended
}

/// Ctrl+C, or how a service manager stops a program.
async fn told_to_stop() {
    let Ok(mut terminate) = signal(SignalKind::terminate()) else {
        return pending().await;
    };
    tokio::select! {
        _ = ctrl_c() => {}
        _ = terminate.recv() => {}
    }
}

/// Joins the hub of `config`, or reads the one that this computer joined.
async fn join_or_read(config: ArmConfig, file: &Path) -> Result<SavedHub> {
    let (Some(hub), Some(code)) = (config.hub, config.code) else {
        let saved = joined_hub(file)?;
        println!("This computer is an arm of the hub at {}", saved.hub);
        return Ok(saved);
    };

    let hub = hub.origin().ascii_serialization();
    let name = config.name.map_or_else(computer_name, Ok)?;
    // The hub's own rule, asked here: a long name would not fit in the body that the hub reads.
    let name =
        ArmName::try_from(name).map_err(|why| anyhow!("{why} Give another name with --name."))?;
    // Before the code is used: a token that cannot be saved is lost.
    create_folder(file.parent().context("the arm has no folder")?)?;
    // Only for the hub that gave it. A damaged file has none, and joining again is the way out.
    let old = read_hub(file).ok().flatten();
    let old_token = old.filter(|old| old.hub == hub).map(|old| old.token);
    let token = trade_code(&hub, code, name.as_str().to_string(), old_token).await?;
    let saved = SavedHub { hub, token };
    write_secret_file(file, &serde_json::to_string_pretty(&saved)?)?;
    println!(
        "Joined. This computer is now an arm of the hub at {}",
        saved.hub
    );
    Ok(saved)
}

pub(super) fn hub_file(data_dir: Option<PathBuf>) -> Result<PathBuf> {
    let folder = match data_dir {
        Some(parent) => parent.join(ARM_FOLDER),
        None => default_arm_dir()?,
    };
    Ok(folder.join(HUB_FILE))
}

pub(super) fn joined_hub(file: &Path) -> Result<SavedHub> {
    read_hub(file)?.context(
        "This computer has not joined a hub. Make a code on the hub, then run: polvo arm --hub <address> --code <code>",
    )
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
        Ok(SavedHub { hub, token }) if is_plain(&token) => Ok(Some(SavedHub { hub, token })),
        // The error can hold a part of the token.
        _ => bail!(
            "{} is damaged. Join again with a new code from the hub.",
            file.display()
        ),
    }
}

/// Whether this can be a token. The hub chose it, and it goes into a header and to Git, which reads
/// its answer line by line: so visible ASCII only.
fn is_plain(token: &str) -> bool {
    (1..=LONGEST_TOKEN).contains(&token.len()) && token.bytes().all(|byte| byte.is_ascii_graphic())
}

pub(super) fn create_folder(folder: &Path) -> Result<()> {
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

/// Gives the hub the code and returns the arm's token. The old token tells the hub that this is an
/// arm it knows, which then keeps its place in the list.
async fn trade_code(
    hub: &str,
    code: String,
    name: String,
    old_token: Option<String>,
) -> Result<String> {
    let mut request = hub_client(hub)?
        .post(format!("{hub}/api/v1/arms/join"))
        .json(&JoinRequest { code, name });
    if let Some(token) = old_token {
        request = request.bearer_auth(token);
    }
    let response = request
        .send()
        .await
        // The cause can name what the other side showed, such as the names in its certificate.
        .map_err(|why| anyhow!(printable(&format!("{:#}", Error::from(why)))))
        .with_context(|| format!("could not reach the hub at {hub}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(refusal(hub, response).await.1);
    }
    match response.json::<JoinResponse>().await {
        Ok(joined) if is_plain(&joined.token) => Ok(joined.token),
        Ok(_) => bail!(
            "This computer did not join: the hub at {hub} gave it a token that no Polvo hub makes."
        ),
        Err(_) => Err(not_a_hub(hub, status)),
    }
}

/// Sends the code and the token to the hub's address and to no other.
pub(super) fn hub_client(hub: &str) -> Result<Client> {
    // Checked again here: the address can come from the saved file.
    let url = parse_hub_url(hub).map_err(|why| anyhow!("{hub}: {why}"))?;
    let mut client = Client::builder()
        .timeout(Duration::from_secs(30))
        // HTTP/2 has no upgrade to a WebSocket as HTTP/1.1 has it.
        .http1_only()
        .redirect(redirect::Policy::none());
    if is_loopback(&url) {
        // A proxy would read the secrets. Any other hub has https, and there a proxy only passes on
        // what it cannot read; some networks have no other way out.
        client = client.no_proxy();
    }
    Ok(client.build()?)
}

/// The hub's code for why it refused, and what it said. An answer that is not the hub's has no code.
pub(super) async fn refusal(hub: &str, response: Response) -> (Option<String>, Error) {
    let status = response.status();
    match response.json::<ApiErrorEnvelope>().await {
        Ok(refusal) => {
            let said = printable(&refusal.error.message);
            (Some(refusal.error.code), anyhow!(said))
        }
        Err(_) => (None, not_a_hub(hub, status)),
    }
}

/// Text from the hub's address, made safe to print. Whoever answers there must not steer the
/// terminal, forge a line or fill the screen.
pub(super) fn printable(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(500).collect()
}

fn not_a_hub(hub: &str, status: StatusCode) -> Error {
    // A 502 or 503 comes from a proxy that is there: the address is right.
    let advice = if status.is_server_error() {
        ""
    } else {
        " Check the address."
    };
    anyhow!("{hub} did not answer as a hub does (status {status}).{advice}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_from_the_hub_cannot_steer_the_terminal_or_fill_it() {
        let forged = "No.\x1b]0;title\x07\x1b[2J\r\nConnected\u{9b}2J";
        assert_eq!(printable(forged), "No.]0;title[2JConnected2J");
        assert_eq!(printable(&"é".repeat(1_000_000)), "é".repeat(500));
    }
}
