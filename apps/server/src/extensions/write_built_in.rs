//! The extensions that come with Polvo, written into the data folder at each start.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{Context, Result, bail};

use super::EXTENSIONS_DIR;
use crate::types::ExtensionId;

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

#[cfg(test)]
mod tests {
    use super::super::{installed, load};
    use super::*;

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
        assert_eq!(
            names.collect::<Vec<_>>(),
            ["github", "my-slack", "polvo", "slack"]
        );
        // Nothing else stays behind: not the old folder, and not where the new one was written.
        let extensions = tmp.path().join("extensions");
        assert_eq!(std::fs::read_dir(extensions).unwrap().count(), 4);
    }

    #[test]
    fn a_folder_named_polvo_that_someone_made_is_replaced() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("extensions/polvo");
        std::fs::create_dir_all(&dir).unwrap();
        let mine = "api: 0\ntitle: Mine\nactions: { a: { description: A, run: [a] } }";
        std::fs::write(dir.join("extension.yaml"), mine).unwrap();
        write_built_in(tmp.path()).unwrap();
        let manifest = load(tmp.path(), &"polvo".parse().unwrap())
            .unwrap()
            .manifest;
        assert_eq!(manifest.title, "Polvo");
        assert!(manifest.actions.is_empty());
        assert_eq!(manifest.events.keys().collect::<Vec<_>>(), ["task-done"]);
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
}
