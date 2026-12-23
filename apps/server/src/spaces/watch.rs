use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use notify::event::{EventKind, ModifyKind};
use notify::{Config, Event, PathOp, RecommendedWatcher, Watcher};
use tokio::sync::Notify;
use tokio::time::{Instant, sleep_until};
use tracing::warn;

use crate::spaces::fs::is_hidden;

const PAUSE: Duration = Duration::from_millis(500);

/// What the system says about the watched folders, or `None` to stop.
type Report = Option<notify::Result<Event>>;

/// Watches the folders of a space that Files shows, until it is dropped. It follows no links, and
/// it never enters a folder that Files hides, so a build there costs nothing.
pub struct FileWatch {
    changed: Arc<Notify>,
    next: Instant,
    reports: Sender<Report>,
}

impl FileWatch {
    /// Returns at once. Adding the folders can take long on a slow disk, so a thread does it, and
    /// then reports one change: a file may have changed before its folder was watched.
    pub fn start(folders: Vec<PathBuf>) -> Self {
        let changed = Arc::new(Notify::new());
        let (reports, received) = channel();
        std::thread::spawn({
            let (changed, reports) = (changed.clone(), reports.clone());
            move || follow(folders, reports, received, changed)
        });
        Self {
            changed,
            next: Instant::now(),
            reports,
        }
    }

    /// Waits for a change that Files shows. Reports at most one each half second, and always
    /// one after the last change.
    pub async fn changed(&mut self) {
        sleep_until(self.next).await;
        self.changed.notified().await;
        self.next = Instant::now() + PAUSE;
    }
}

impl Drop for FileWatch {
    fn drop(&mut self) {
        let _ = self.reports.send(None);
    }
}

fn follow(
    folders: Vec<PathBuf>,
    reports: Sender<Report>,
    received: Receiver<Report>,
    changed: Arc<Notify>,
) {
    let roots: Vec<PathBuf> = folders
        .iter()
        .filter_map(|f| f.canonicalize().ok())
        .collect();
    let report = move |event| {
        let _ = reports.send(Some(event));
    };
    let config = Config::default().with_follow_symlinks(false);
    let mut watcher = match RecommendedWatcher::new(report, config) {
        Ok(watcher) => watcher,
        // Then no change is reported.
        Err(err) => return warn!(error = %err, "Polvo cannot watch the files of a space"),
    };
    for root in &roots {
        watch_shown_folders(&mut watcher, root);
    }
    changed.notify_one();

    while let Ok(Some(report)) = received.recv() {
        // After an error, changes may be missing.
        let Ok(event) = report else {
            changed.notify_one();
            continue;
        };
        if event.need_rescan() {
            for root in &roots {
                watch_shown_folders(&mut watcher, root);
            }
        } else if !is_visible_change(&event, &roots) {
            continue;
        } else if matches!(
            event.kind,
            EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(_))
        ) {
            // A new folder can have files already. The change is reported after it is watched,
            // so the page reads them.
            for path in event.paths.iter().filter(|path| is_shown(path, &roots)) {
                watch_shown_folders(&mut watcher, path);
            }
        }
        changed.notify_one();
    }
}

/// Watches `folder` and each folder in it that Files shows, one by one: a watch of a whole tree
/// would also enter the hidden ones, which are most of a project with a build folder.
fn watch_shown_folders(watcher: &mut RecommendedWatcher, folder: &Path) {
    // A link is no folder here, and neither is a file.
    if !folder.symlink_metadata().is_ok_and(|kind| kind.is_dir()) {
        return;
    }
    let mut folders = vec![folder.to_path_buf()];
    add_shown_folders(folder, &mut folders);
    let mut watches: Vec<PathOp> = folders
        .into_iter()
        .map(PathOp::watch_non_recursive)
        .collect();
    // A folder that is gone by now stops the rest.
    while let Err(err) = watcher.update_paths(std::mem::take(&mut watches))
        && err.origin.is_some()
    {
        watches = err.remaining;
    }
}

/// Adds the folders in `folder` that Files shows, at any depth.
fn add_shown_folders(folder: &Path, folders: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let shown = entry
            .file_name()
            .to_str()
            .is_some_and(|name| !is_hidden(name));
        if shown && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            folders.push(entry.path());
            add_shown_folders(&entry.path(), folders);
        }
    }
}

/// Reading a file can change its times, which is metadata. Files shows no metadata.
fn is_visible_change(event: &Event, roots: &[PathBuf]) -> bool {
    let about_content = !matches!(
        event.kind,
        EventKind::Access(_) | EventKind::Modify(ModifyKind::Metadata(_))
    );
    about_content && event.paths.iter().any(|path| is_shown(path, roots))
}

fn is_shown(path: &Path, roots: &[PathBuf]) -> bool {
    roots.iter().any(|root| {
        path.strip_prefix(root).is_ok_and(|inside| {
            !inside
                .components()
                .any(|part| part.as_os_str().to_str().is_some_and(is_hidden))
        })
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tokio::time::timeout;

    use super::*;

    const SOON: Duration = Duration::from_secs(10);
    const QUIET: Duration = Duration::from_millis(1500);

    /// A watch of a folder with `src` and a hidden `node_modules`, after its first report.
    async fn watched() -> (tempfile::TempDir, FileWatch) {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("src")).unwrap();
        fs::create_dir_all(dir.path().join("node_modules/pkg")).unwrap();
        let mut watch = FileWatch::start(vec![dir.path().to_path_buf()]);
        timeout(SOON, watch.changed())
            .await
            .expect("no report when the watch was ready");
        // What the system still says about the folders made above.
        tokio::time::sleep(Duration::from_millis(300)).await;
        while timeout(Duration::from_millis(700), watch.changed())
            .await
            .is_ok()
        {}
        (dir, watch)
    }

    #[test]
    fn the_walk_stays_out_of_hidden_folders_and_links() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for folder in [
            "src/deep",
            "target/debug/deps",
            "node_modules/pkg",
            ".git/objects",
            "dist",
        ] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("target"), root.join("link")).unwrap();
        let mut folders = Vec::new();
        add_shown_folders(&root, &mut folders);
        folders.sort();
        assert_eq!(folders, [root.join("src"), root.join("src/deep")]);
    }

    #[tokio::test]
    async fn a_change_in_a_shown_folder_is_reported_and_one_in_a_hidden_folder_is_not() {
        let (dir, mut watch) = watched().await;
        fs::write(dir.path().join("node_modules/pkg/index.js"), "x").unwrap();
        fs::create_dir_all(dir.path().join("target/debug")).unwrap();
        fs::write(dir.path().join("target/debug/out"), "x").unwrap();
        assert!(
            timeout(QUIET, watch.changed()).await.is_err(),
            "a hidden change was reported"
        );

        fs::write(dir.path().join("src/main.rs"), "x").unwrap();
        timeout(SOON, watch.changed())
            .await
            .expect("a change in src was not reported");
    }

    #[tokio::test]
    async fn a_folder_made_later_is_watched_with_what_is_in_it() {
        let (dir, mut watch) = watched().await;
        fs::create_dir_all(dir.path().join("docs/guide")).unwrap();
        fs::write(dir.path().join("docs/guide/a.md"), "x").unwrap();
        timeout(SOON, watch.changed())
            .await
            .expect("the new folder was not reported");
        while timeout(QUIET, watch.changed()).await.is_ok() {}

        fs::write(dir.path().join("docs/guide/b.md"), "x").unwrap();
        timeout(SOON, watch.changed())
            .await
            .expect("a file in the new folder was not reported");
    }
}
