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

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;

use crate::types::{ActionName, ExtensionId};

pub use action::{ActionCall, ActionOutcome, run_action, runnable_action};
pub use connection::{
    Connection, ConnectionError, connected_actions, connection_for, needed, save_connection,
    saved_connection,
};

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
}

/// An extension as it is on disk now.
#[derive(Debug)]
pub struct Extension {
    pub id: ExtensionId,
    pub dir: PathBuf,
    pub manifest: Manifest,
}

/// The extensions that come with Polvo, as `extensions/` of the repository has them.
#[derive(rust_embed::RustEmbed)]
#[folder = "../../extensions"]
struct BuiltIn;

/// Writes the extensions that come with Polvo into `extensions/` of the data folder.
///
/// The folder of such an extension is Polvo's: each start makes it again, whole, as this version
/// has it. So a release brings the new files, and a change that someone made there is gone at
/// the next start. Who wants another Slack copies the folder under another name, which is then
/// an extension of its own that Polvo never writes.
///
/// A link at the folder's place is removed and not followed. If `extensions/` itself is a link,
/// nothing is written: it leads out of the data folder.
pub fn write_built_in(data_dir: &Path) -> Result<()> {
    let root = data_dir.join(EXTENSIONS_DIR);
    if std::fs::symlink_metadata(&root).is_ok_and(|meta| meta.is_symlink()) {
        bail!("{} is a link, and Polvo follows none", root.display());
    }
    std::fs::create_dir_all(&root)
        .with_context(|| format!("failed to create {}", root.display()))?;
    let files: Vec<_> = BuiltIn::iter().collect();
    // Only a folder whose name is an id: a debug build reads `extensions/` of the repository
    // as it is on disk.
    let ids: BTreeSet<&str> = files
        .iter()
        .filter_map(|file| Some(file.split_once('/')?.0))
        .filter(|id| id.parse::<ExtensionId>().is_ok())
        .collect();
    // Each folder is written here first and then put in place, and the old one is moved here:
    // a start that is cut off leaves the old folder or the new one, and never half of one. The
    // name is no id, and no other server that starts on this data folder has the same.
    let staging = tempfile::Builder::new()
        .prefix(".new.")
        .tempdir_in(&root)
        .with_context(|| format!("failed to write in {}", root.display()))?;
    for id in ids {
        let fresh = staging.path().join(id);
        for file in &files {
            let Some(rel) = file.strip_prefix(id).and_then(|rel| rel.strip_prefix('/')) else {
                continue;
            };
            let to = fresh.join(rel);
            let folder = to.parent().expect("a file in a folder");
            std::fs::create_dir_all(folder)
                .with_context(|| format!("failed to create {}", folder.display()))?;
            let content = BuiltIn::get(file).expect("a file that was listed").data;
            std::fs::write(&to, content)
                .with_context(|| format!("failed to write {}", to.display()))?;
        }
        let dir = root.join(id);
        let old = staging.path().join(format!("{id}.old"));
        let had_old = match std::fs::rename(&dir, &old) {
            Ok(()) => true,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => false,
            Err(err) => {
                return Err(err).with_context(|| format!("failed to replace {}", dir.display()));
            }
        };
        if let Err(err) = std::fs::rename(&fresh, &dir) {
            if had_old {
                let _ = std::fs::rename(&old, &dir);
            }
            return Err(err).with_context(|| format!("failed to write {}", dir.display()));
        }
    }
    // With the old folders in it. A link among them is removed and not followed.
    let leftover = staging.path().to_path_buf();
    staging
        .close()
        .with_context(|| format!("failed to remove {}", leftover.display()))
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
    let manifest: Manifest = serde_yaml::from_value(yaml)?;
    if manifest.title.trim().is_empty() {
        bail!("`title` must not be empty");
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
    fn each_start_writes_the_folder_of_slack_again_and_no_other() {
        let tmp = tempfile::tempdir().unwrap();
        let slack = tmp.path().join("extensions/slack");
        write_built_in(tmp.path()).unwrap();
        let id: ExtensionId = "slack".parse().unwrap();
        let manifest = load(tmp.path(), &id).unwrap().manifest;
        assert_eq!(manifest.actions["post"].run, ["python3", "actions/post.py"]);
        assert_eq!(manifest.credentials[0].key, "bot_token");
        let script = std::fs::read(slack.join("actions/post.py")).unwrap();
        assert!(slack.join("skills/slack/SKILL.md").is_file());

        // The owner changed a file, added one and removed one, and copied the folder.
        std::fs::write(slack.join("actions/post.py"), "print('{}')").unwrap();
        std::fs::write(slack.join("actions/mine.py"), "").unwrap();
        std::fs::remove_file(slack.join("extension.yaml")).unwrap();
        let copy = tmp.path().join("extensions/my-slack");
        std::fs::create_dir_all(&copy).unwrap();
        std::fs::write(copy.join("extension.yaml"), "api: 0\ntitle: Mine").unwrap();
        write_built_in(tmp.path()).unwrap();
        assert_eq!(
            std::fs::read(slack.join("actions/post.py")).unwrap(),
            script
        );
        assert!(!slack.join("actions/mine.py").exists());
        assert!(load(tmp.path(), &id).is_ok());
        let mine = load(tmp.path(), &"my-slack".parse().unwrap()).unwrap();
        assert_eq!(mine.manifest.title, "Mine");
        let names = installed(tmp.path())
            .unwrap()
            .into_iter()
            .map(|(id, _)| id.to_string());
        assert_eq!(names.collect::<Vec<_>>(), ["my-slack", "slack"]);
        // Nothing else stays behind: not the old folder, and not where the new one was written.
        let extensions = tmp.path().join("extensions");
        assert_eq!(std::fs::read_dir(extensions).unwrap().count(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_at_the_place_of_slack_is_removed_and_not_followed() {
        let tmp = tempfile::tempdir().unwrap();
        let outside = tmp.path().join("outside");
        std::fs::create_dir_all(outside.join("actions")).unwrap();
        std::fs::write(outside.join("actions/post.py"), "mine").unwrap();
        std::fs::create_dir_all(tmp.path().join("extensions")).unwrap();
        let slack = tmp.path().join("extensions/slack");
        std::os::unix::fs::symlink(&outside, &slack).unwrap();

        write_built_in(tmp.path()).unwrap();
        assert!(slack.symlink_metadata().unwrap().is_dir());
        assert_eq!(
            std::fs::read(outside.join("actions/post.py")).unwrap(),
            b"mine"
        );
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn nothing_is_written_through_a_link_at_the_place_of_extensions() {
        let tmp = tempfile::tempdir().unwrap();
        let outside = tmp.path().join("outside");
        std::fs::create_dir_all(outside.join("slack")).unwrap();
        std::fs::write(outside.join("slack/mine.py"), "mine").unwrap();
        let data = tmp.path().join("data");
        std::fs::create_dir_all(&data).unwrap();
        std::os::unix::fs::symlink(&outside, data.join("extensions")).unwrap();

        let err = write_built_in(&data).unwrap_err();
        assert!(format!("{err:#}").contains("is a link"), "{err:#}");
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 1);
        assert_eq!(std::fs::read_dir(outside.join("slack")).unwrap().count(), 1);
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
