//! Extensions: what is specific to one service, as a folder in `extensions/` of Polvo's data
//! folder, once for the whole install.
//!
//! The folder holds `extension.yaml` and the programs it names. Polvo reads the manifest and
//! never runs the programs itself: each call of an action gets a sandbox of its own. No sandbox
//! of an agent mounts `extensions/`.

mod action;
mod connection;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;

use crate::types::{ActionName, ExtensionId};

pub use action::{ActionCall, ActionOutcome, run_action};
pub use connection::{Connection, ConnectionError, needed, save_connection, saved_connection};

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
    /// connection has all of them.
    #[serde(default)]
    pub credentials: Vec<Field>,
    /// Plain text that a space may set, such as a channel. Each may stay empty.
    #[serde(default)]
    pub settings: Vec<Field>,
    /// By the part of the name after the dot: `post` is `slack.post`.
    #[serde(default)]
    pub actions: BTreeMap<String, ActionProgram>,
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
    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(text: &str) -> String {
        let err = read_manifest(&"slack".parse().unwrap(), text).unwrap_err();
        format!("{err:#}")
    }

    #[test]
    fn a_manifest_names_its_actions() {
        let text = "api: 0\ntitle: Slack\nactions:\n  post:\n    description: Post a message\n    run: [python3, actions/post.py]\n";
        let manifest = read_manifest(&"slack".parse().unwrap(), text).unwrap();
        assert_eq!(manifest.title, "Slack");
        assert_eq!(manifest.actions["post"].run, ["python3", "actions/post.py"]);
        // A `help` of spaces only is none.
        let fields = "api: 0\ntitle: Slack\ncredentials:\n  - { key: a, label: A, help: \" Find it there. \" }\n  - { key: b, label: B, help: \"  \" }";
        let manifest = read_manifest(&"slack".parse().unwrap(), fields).unwrap();
        let help = manifest
            .credentials
            .iter()
            .map(|field| field.help.as_deref());
        assert_eq!(help.collect::<Vec<_>>(), [Some("Find it there."), None]);
        // Every part is optional: an extension may bring only a skill.
        assert!(read_manifest(&"notes".parse().unwrap(), "api: 0\ntitle: Notes").is_ok());
    }

    #[test]
    fn a_version_or_a_key_that_polvo_does_not_know_is_refused() {
        assert!(refused("title: Slack").contains("must start with `api: 0`"));
        assert!(refused("api: 1\ntitle: Slack").contains("`api: 1`"));
        assert!(refused("api: \"0\"\ntitle: Slack").contains("reads only `api: 0`"));
        assert!(refused("api: 0\ntitle: Slack\npage: page/").contains("unknown field `page`"));
        let action = |body: &str| format!("api: 0\ntitle: Slack\nactions:\n  {body}");
        assert!(
            refused(&action("post: { description: Post, run: [x], retry: 2 }")).contains("retry")
        );
        assert!(refused(&action("post: { description: Post, run: [] }")).contains("slack.post"));
        assert!(refused(&action("post: { description: Post, run: [''] }")).contains("slack.post"));
        assert!(refused(&action("Post_It: { description: Post, run: [x] }")).contains("Post_It"));
        assert!(refused("api: 0\ntitle: ' '").contains("title"));
    }

    #[test]
    fn a_manifest_lists_the_fields_of_a_connection() {
        let text = "api: 0\ntitle: Slack\ncredentials:\n  - { key: bot_token, label: Bot token }\nsettings:\n  - { key: channel, label: Channel }\n";
        let manifest = read_manifest(&"slack".parse().unwrap(), text).unwrap();
        assert_eq!(manifest.credentials[0].key, "bot_token");
        assert_eq!(manifest.settings[0].label, "Channel");

        let fields = |list: &str, body: &str| format!("api: 0\ntitle: Slack\n{list}: [{body}]");
        let token = "{ key: bot_token, label: Bot token }";
        for (text, why) in [
            (
                fields("credentials", "{ key: Bot-Token, label: x }"),
                "Bot-Token",
            ),
            (fields("settings", "{ key: '', label: x }"), "is not a key"),
            (fields("credentials", &format!("{token}, {token}")), "twice"),
            (fields("settings", "{ key: channel, label: ' ' }"), "label"),
            (fields("settings", "{ key: channel }"), "label"),
            (
                fields("settings", "{ key: a, label: b, type: secret }"),
                "type",
            ),
        ] {
            assert!(refused(&text).contains(why), "{text}: {}", refused(&text));
        }
    }

    #[test]
    fn an_id_is_a_safe_folder_name_and_an_action_has_two_parts() {
        for bad in ["", "..", "a/b", "Slack", "a.b", "a_b", "a b"] {
            assert!(bad.parse::<ExtensionId>().is_err(), "{bad}");
        }
        let name: ActionName = "cal-com.book-2".parse().unwrap();
        assert_eq!(name.extension.as_str(), "cal-com");
        assert_eq!(name.action(), "book-2");
        assert_eq!(name.to_string(), "cal-com.book-2");
        for bad in ["slack", "slack.", ".post", "slack.post.now", "../x.post"] {
            assert!(bad.parse::<ActionName>().is_err(), "{bad}");
        }
    }
}
