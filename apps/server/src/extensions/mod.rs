//! Extensions: what is specific to one service, as a folder in `extensions/` of Polvo's data
//! folder, once for the whole install.
//!
//! The folder holds `extension.yaml` and the programs it names. Polvo reads the manifest and
//! never runs the programs itself: each call of an action gets a sandbox of its own. No sandbox
//! of an agent mounts `extensions/`.
//!
//! Some extensions come with Polvo, from `extensions/` of the repository: `write_built_in`.

mod action;
mod connection;
mod receive;
mod setup;
mod signature;
mod write_built_in;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use http::HeaderName;
use serde::Deserialize;

use crate::types::{ActionName, EventName, ExtensionId};

pub use action::{ActionCall, ActionOutcome, run_action, runnable_action};
pub use connection::{
    Connection, ConnectionError, Save, WebhookConnection, connected_actions, connection_for,
    needed, read_connection, save_connection, saved_connection, webhook_connection,
};
pub use receive::{MAX_EVENT_BYTES, ReceiveError, ReceiveInput, ReceivedEvent, run_receive};
pub use setup::setup;
pub use signature::{MAX_TIMESTAMP_DRIFT, SignatureError, VerifiedWebhook, verify_webhook};
pub use write_built_in::write_built_in;

/// The version of the manifest that this Polvo reads. It may still change while it is 0.
pub const API: u64 = 0;
const EXTENSIONS_DIR: &str = "extensions";
const MANIFEST_FILE: &str = "extension.yaml";

/// `extension.yaml`. A key that is not here is refused, so that an extension written for a
/// later Polvo fails when it is read, and not in the middle of its work.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub api: u64,
    pub title: String,
    /// The secrets that a space gives to connect the extension, such as a bot token. A
    /// connection has all of them, except one that `is_optional`.
    #[serde(default)]
    pub credentials: Vec<Field>,
    /// Plain text that a space may set, such as a channel. Each may stay empty.
    #[serde(default)]
    pub settings: Vec<Field>,
    /// By the part of the name after the dot: `post` is `slack.post`.
    #[serde(default)]
    pub actions: BTreeMap<String, ActionProgram>,
    /// How Polvo checks incoming webhooks before running `receive`.
    pub webhook: Option<WebhookConfig>,
    /// Events this extension can emit, by the part of the name after the dot: `mention` is
    /// `slack.mention`.
    #[serde(default)]
    pub events: BTreeMap<String, EventSpec>,
    /// The program that turns a verified webhook into an event or `null`.
    pub receive: Option<ReceiveProgram>,
    /// What the page shows to set the extension up. Read by [`setup()`] and not here, so that a
    /// mistake in it stops nothing else.
    pub setup: Option<serde_yaml::Value>,
}

impl Manifest {
    /// Whether a space can connect without this credential. That is the secret of the webhook:
    /// without it the space receives no event, and its actions work.
    pub fn is_optional(&self, credential: &Field) -> bool {
        self.webhook
            .as_ref()
            .is_some_and(|webhook| webhook.secret == credential.key)
    }
}

/// How Polvo checks signed webhooks for an extension.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "WebhookKeys")]
pub struct WebhookConfig {
    /// The signature scheme that Polvo checks in the core.
    pub signing: WebhookSigning,
    /// More headers that `receive` gets, as they came. They are not signed.
    pub headers: Vec<HeaderName>,
    /// The key of the credential in `credentials` that holds the signing secret.
    pub secret: String,
}

/// A webhook signature scheme that Polvo checks in the core. A manifest says at most where the
/// signature is: what is signed, and how it is written, is part of the scheme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebhookSigning {
    /// Slack Events API v0: HMAC-SHA256 over `v0:<timestamp>:<raw body>`, within five minutes.
    SlackV0,
    /// HMAC-SHA256 over the raw body, as hex, with or without `sha256=` before it. No time is
    /// signed, so a request never gets too old.
    HmacSha256 { signature_header: HeaderName },
}

/// `webhook` as it is written in the manifest.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WebhookKeys {
    signing: SigningKey,
    signature_header: Option<String>,
    #[serde(default)]
    headers: Vec<String>,
    secret: String,
}

#[derive(Deserialize)]
enum SigningKey {
    #[serde(rename = "slack-v0")]
    SlackV0,
    #[serde(rename = "hmac-sha256")]
    HmacSha256,
}

impl TryFrom<WebhookKeys> for WebhookConfig {
    type Error = anyhow::Error;

    fn try_from(keys: WebhookKeys) -> Result<Self> {
        let signing = match (keys.signing, keys.signature_header) {
            (SigningKey::SlackV0, None) => WebhookSigning::SlackV0,
            (SigningKey::SlackV0, Some(_)) => {
                bail!("`webhook.signature_header` is not for `slack-v0`, which has its own headers")
            }
            (SigningKey::HmacSha256, Some(name)) => WebhookSigning::HmacSha256 {
                signature_header: header_name("webhook.signature_header", &name)?,
            },
            (SigningKey::HmacSha256, None) => bail!(
                "`webhook.signature_header` is needed with `hmac-sha256`: the header that holds the signature"
            ),
        };
        let headers = more_headers(&signing, &keys.headers)?;
        Ok(Self {
            signing,
            headers,
            secret: keys.secret,
        })
    }
}

/// How many headers `webhook.headers` may name.
const MAX_MORE_HEADERS: usize = 8;

/// A header with one of these in its name is never given to `receive`, whose answer can reach an
/// agent: a proxy may have put a credential in it, or the address of the webhook. By a part of the
/// name, since each proxy has names of its own, such as `x-amzn-oidc-accesstoken`. Too many names
/// are refused rather than too few: one can be allowed later, and none can be taken back.
const PRIVATE_IN_A_NAME: [&str; 14] = [
    "auth",
    "cookie",
    "token",
    "secret",
    "key",
    "pass",
    "credential",
    "jwt",
    "oidc",
    "assertion",
    "session",
    "url",
    "uri",
    "path",
];

/// `webhook.headers`, without what `receive` gets anyway and what it must never get.
fn more_headers(signing: &WebhookSigning, names: &[String]) -> Result<Vec<HeaderName>> {
    if names.len() > MAX_MORE_HEADERS {
        bail!("`webhook.headers` names more than {MAX_MORE_HEADERS} headers");
    }
    let mut headers = Vec::new();
    for name in names {
        let header = header_name("webhook.headers", name)?;
        if let Some(part) = PRIVATE_IN_A_NAME.iter().find(|part| name.contains(*part)) {
            bail!(
                "`webhook.headers`: `{name}` has `{part}` in its name, so it may hold a credential or the address of the webhook"
            );
        }
        if name == "content-type" || signing.headers().contains(&name.as_str()) {
            bail!("`webhook.headers`: `receive` gets `{name}` without naming it here");
        }
        if headers.contains(&header) {
            bail!("`webhook.headers` has `{name}` twice");
        }
        headers.push(header);
    }
    Ok(headers)
}

/// A header that the manifest names under `key`. In lowercase, as `receive` gets it.
fn header_name(key: &str, name: &str) -> Result<HeaderName> {
    HeaderName::from_lowercase(name.as_bytes())
        .map_err(|_| anyhow!("`{key}`: `{name}` is not the name of a header in lowercase"))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventSpec {
    /// What the owner reads before turning the event on.
    pub description: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReceiveProgram {
    /// The program and its arguments, started in the extension's folder: `[python3, receive.py]`.
    pub run: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionProgram {
    /// What an agent reads before it picks the action.
    pub description: String,
    /// The program and its arguments, started in the extension's folder: `[python3, actions/post.py]`.
    pub run: Vec<String>,
}

/// One thing the owner fills in to connect the extension. Its list says what it is: a secret
/// under `credentials`, plain text under `settings`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    /// The key of the value in what an action reads: lowercase letters, digits and `_`.
    pub key: String,
    /// What the settings page calls it.
    pub label: String,
    /// One line that the settings page shows under it, such as where to find a token.
    #[serde(default)]
    pub help: Option<String>,
    /// How a secret starts, such as `xoxb-`: the page then says at once that another one was
    /// pasted. Only for `credentials`.
    #[serde(default)]
    pub prefix: Option<String>,
}

/// An extension as it is on disk now.
#[derive(Debug)]
pub struct Extension {
    pub id: ExtensionId,
    pub dir: PathBuf,
    pub manifest: Manifest,
}

/// Reads `extensions/<id>/extension.yaml`.
///
/// Neither the folder nor the file may be a link. The folder is given to the programs and the
/// file is read by Polvo, and a link would bring in something from outside `extensions/`. A
/// link inside the folder is harmless: there it is followed in the sandbox, which has only the
/// folder.
pub fn load(data_dir: &Path, id: &ExtensionId) -> Result<Extension> {
    let dir = data_dir.join(EXTENSIONS_DIR).join(id.as_str());
    let file = dir.join(MANIFEST_FILE);
    let kind = |path: &Path| match std::fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta.file_type())),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err).with_context(|| format!("failed to read {}", path.display())),
    };
    let link = |what: &str| {
        anyhow!("extension {id}: {what} is a link, and Polvo follows none in {EXTENSIONS_DIR}/")
    };
    match kind(&dir)? {
        Some(kind) if kind.is_dir() => {}
        Some(kind) if kind.is_symlink() => return Err(link("the folder")),
        _ => bail!("there is no extension {id}"),
    }
    match kind(&file)? {
        Some(kind) if kind.is_file() => {}
        Some(kind) if kind.is_symlink() => return Err(link(MANIFEST_FILE)),
        _ => bail!("extension {id} has no {MANIFEST_FILE}"),
    }
    let text = std::fs::read_to_string(&file)
        .with_context(|| format!("failed to read {}", file.display()))?;
    let manifest = read_manifest(id, &text).with_context(|| format!("extension {id}"))?;
    let id = id.clone();
    Ok(Extension { id, dir, manifest })
}

/// Every folder in `extensions/` whose name can be an id, by id. One that cannot be read comes
/// with the reason, so that the owner sees it.
pub fn installed(data_dir: &Path) -> Result<Vec<(ExtensionId, Result<Extension>)>> {
    let dir = data_dir.join(EXTENSIONS_DIR);
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err).with_context(|| format!("failed to read {}", dir.display())),
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        // A link is listed too, and `load` says why Polvo does not read it.
        if let Some(Ok(id)) = name.to_str().map(str::parse::<ExtensionId>)
            && !entry.file_type()?.is_file()
        {
            let extension = load(data_dir, &id);
            found.push((id, extension));
        }
    }
    found.sort_by(|(a, _), (b, _)| a.cmp(b));
    Ok(found)
}

fn read_manifest(id: &ExtensionId, text: &str) -> Result<Manifest> {
    let yaml: serde_yaml::Value = serde_yaml::from_str(text)?;
    // The version first: under another one, the other keys may mean something else.
    match yaml.get("api") {
        Some(api) if api.as_u64() == Some(API) => {}
        Some(api) => bail!(
            "{MANIFEST_FILE} has `api: {}`, and this Polvo reads only `api: {API}`",
            serde_yaml::to_string(api).unwrap_or_default().trim()
        ),
        None => bail!("{MANIFEST_FILE} must start with `api: {API}`"),
    }
    let mut manifest: Manifest = serde_yaml::from_value(yaml)?;
    if manifest.title.trim().is_empty() {
        bail!("`title` must not be empty");
    }
    // A `help` of spaces only is no help: the page has no empty line under the field.
    for field in manifest
        .credentials
        .iter_mut()
        .chain(&mut manifest.settings)
    {
        let help = field.help.take().map(|help| help.trim().to_string());
        field.help = help.filter(|help| !help.is_empty());
    }
    for (list, fields) in [
        ("credentials", &manifest.credentials),
        ("settings", &manifest.settings),
    ] {
        for (at, field) in fields.iter().enumerate() {
            let key = &field.key;
            let is_key = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_';
            if key.is_empty() || !key.bytes().all(is_key) {
                bail!("`{list}`: `{key}` is not a key: use lowercase letters, digits and _");
            }
            if fields[..at].iter().any(|other| other.key == *key) {
                bail!("`{list}` has the key `{key}` twice");
            }
            if field.label.trim().is_empty() {
                bail!("`{list}`: `{key}` needs a `label`");
            }
            if let Some(prefix) = &field.prefix {
                if list == "settings" {
                    bail!("`settings`: `{key}` has a `prefix`, which only a credential can have");
                }
                if prefix.is_empty() || prefix.contains(char::is_whitespace) {
                    bail!("`{list}`: the `prefix` of `{key}` must be text without spaces");
                }
            }
        }
    }
    for (action, program) in &manifest.actions {
        let name = ActionName::of(id, action).map_err(|err| anyhow!(err))?;
        let no_program = program
            .run
            .first()
            .is_none_or(|first| first.trim().is_empty());
        if no_program || program.description.trim().is_empty() {
            bail!("action {name}: `description` and `run` must not be empty");
        }
    }
    for (event, spec) in &manifest.events {
        let name = EventName::of(id, event).map_err(|err| anyhow!(err))?;
        if spec.description.trim().is_empty() {
            bail!("event {name}: `description` must not be empty");
        }
    }
    // Polvo raises its own events. Those of any other extension only come through a webhook.
    let comes_by_webhook = !manifest.events.is_empty() && !id.is_polvo();
    if manifest.webhook.is_some() || manifest.receive.is_some() || comes_by_webhook {
        let Some(webhook) = manifest.webhook.as_ref() else {
            bail!("`webhook` is needed to receive events");
        };
        let Some(receive) = manifest.receive.as_ref() else {
            bail!("`receive` is needed to receive events");
        };
        if manifest.events.is_empty() {
            bail!("`events` must name at least one event");
        }
        if !manifest
            .credentials
            .iter()
            .any(|field| field.key == webhook.secret)
        {
            bail!(
                "`webhook.secret`: `{}` is not in `credentials`",
                webhook.secret
            );
        }
        let no_program = receive
            .run
            .first()
            .is_none_or(|first| first.trim().is_empty());
        if no_program {
            bail!("`receive.run` must not be empty");
        }
    }
    Ok(manifest)
}

#[cfg(test)]
mod tests;
