use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use notify::event::{EventKind, ModifyKind};
use notify::{Config, ErrorKind, Event, EventKindMask, PathOp, RecommendedWatcher, Watcher};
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
    dropped: Arc<AtomicBool>,
}

impl FileWatch {
    /// Returns at once. Adding the folders can take long on a slow disk, so a thread does it. A
    /// change before a folder is watched is not reported: a report then would make every page
    /// load its files twice.
    pub fn start(folders: Vec<PathBuf>) -> Self {
        let changed = Arc::new(Notify::new());
        let (reports, received) = channel();
        let dropped = Arc::new(AtomicBool::new(false));
        std::thread::spawn({
            let (changed, reports, dropped) = (changed.clone(), reports.clone(), dropped.clone());
            move || follow(folders, reports, received, changed, dropped)
        });
        Self {
            changed,
            next: Instant::now(),
            reports,
            dropped,
        }
    }

    /// Reports once when all folders are watched. For a watch that takes the place of another: it
    /// covers what the old one had not reported yet and what changes before this one is ready.
    pub fn report_when_ready(&self) {
        // The thread reads its reports after it has added the folders.
        let missing = notify::Error::generic("changes before the watch was ready");
        let _ = self.reports.send(Some(Err(missing)));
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
        // A walk through many folders ends early, and the thread after it.
        self.dropped.store(true, Ordering::Relaxed);
        let _ = self.reports.send(None);
    }
}

fn follow(
    folders: Vec<PathBuf>,
    reports: Sender<Report>,
    received: Receiver<Report>,
    changed: Arc<Notify>,
    dropped: Arc<AtomicBool>,
) {
    let roots: Vec<PathBuf> = folders
        .iter()
        .filter_map(|f| f.canonicalize().ok())
        .collect();
    let report = move |event| {
        let _ = reports.send(Some(event));
    };
    // Not what a read does to a folder: the walk below reads every folder it has just watched.
    let kinds = EventKindMask::CREATE
        | EventKindMask::REMOVE
        | EventKindMask::MODIFY_DATA
        | EventKindMask::MODIFY_NAME;
    let config = Config::default()
        .with_follow_symlinks(false)
        .with_event_kinds(kinds);
    let watcher = match RecommendedWatcher::new(report, config) {
        Ok(watcher) => watcher,
        // Then no change is reported.
        Err(err) => return warn!(error = %err, "Polvo cannot watch the files of a space"),
    };
    let mut watches = Watches {
        watcher,
        full: false,
        dropped,
    };
    for root in &roots {
        watches.add_shown_folders(root);
    }

    while let Ok(Some(report)) = received.recv() {
        // After an error, or before the watch was ready, changes may be missing.
        let Ok(event) = report else {
            changed.notify_one();
            continue;
        };
        if event.need_rescan() {
            for root in &roots {
                watches.add_shown_folders(root);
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
                watches.add_shown_folders(path);
            }
        }
        changed.notify_one();
    }
}

struct Watches {
    watcher: RecommendedWatcher,
    /// The system watches as many folders as it allows.
    full: bool,
    dropped: Arc<AtomicBool>,
}

impl Watches {
    /// Watches `folder` and each folder in it that Files shows, one by one: a watch of a whole
    /// tree would also enter the hidden ones, which are most of a project with a build folder.
    fn add_shown_folders(&mut self, folder: &Path) {
        each_level(folder, |level| self.add(level));
    }

    /// Says whether more folders can be added.
    fn add(&mut self, folders: &[PathBuf]) -> bool {
        if self.full || self.dropped.load(Ordering::Relaxed) {
            return false;
        }
        let mut watches: Vec<PathOp> = folders.iter().map(PathOp::watch_non_recursive).collect();
        while let Err(err) = self.watcher.update_paths(std::mem::take(&mut watches)) {
            if matches!(err.source.kind, ErrorKind::MaxFilesWatch) {
                self.full = true;
                warn!(
                    "the system watches no more folders, so Polvo will miss changes of files; \
                     on Linux, raise fs.inotify.max_user_watches"
                );
                return false;
            }
            if err.origin.is_none() {
                break;
            }
            // A folder that is gone by now stopped the rest.
            watches = err.remaining;
        }
        true
    }
}

/// Gives `watch` the folder, then the folders in it that Files shows, then those in them, and
/// so on, until `watch` says no. Each level is watched before it is read: a folder made in
/// between is then either read here or reported as new.
fn each_level(folder: &Path, mut watch: impl FnMut(&[PathBuf]) -> bool) {
    // A link is no folder here, and neither is a file.
    if !folder.symlink_metadata().is_ok_and(|kind| kind.is_dir()) {
        return;
    }
    let mut level = vec![folder.to_path_buf()];
    while !level.is_empty() && watch(&level) {
        level = level.iter().flat_map(|f| shown_folders(f)).collect();
    }
}

fn shown_folders(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let shown = entries.filter(|entry| {
        entry
            .file_name()
            .to_str()
            .is_some_and(|name| !is_hidden(name))
            && entry.file_type().is_ok_and(|kind| kind.is_dir())
    });
    shown.map(|entry| entry.path()).collect()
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

    /// A watch of a folder with `src` and a hidden `node_modules`, once it reports changes.
    async fn watched() -> (tempfile::TempDir, FileWatch) {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("src")).unwrap();
        fs::create_dir_all(dir.path().join("node_modules/pkg")).unwrap();
        let mut watch = FileWatch::start(vec![dir.path().to_path_buf()]);
        let started = Instant::now();
        loop {
            assert!(started.elapsed() < SOON, "the watch reports nothing");
            fs::write(dir.path().join("src/first.md"), "x").unwrap();
            if timeout(Duration::from_millis(300), watch.changed())
                .await
                .is_ok()
            {
                break;
            }
        }
        // What the system still says about the folders and the file made above.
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
        each_level(&root, |level| {
            folders.extend_from_slice(level);
            true
        });
        assert_eq!(
            folders,
            [root.clone(), root.join("src"), root.join("src/deep")]
        );
    }

    /// A folder is read after it is watched. Read before, a folder made between the two would
    /// have no watch and no report, as on Linux during a checkout.
    #[test]
    fn a_folder_made_once_its_parent_is_watched_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        fs::create_dir(&src).unwrap();
        let mut folders = Vec::new();
        each_level(dir.path(), |level| {
            if level.contains(&src) {
                fs::create_dir(src.join("late")).unwrap();
            }
            folders.extend_from_slice(level);
            true
        });
        assert!(folders.contains(&src.join("late")), "{folders:?}");
    }

    #[test]
    fn the_walk_stops_when_no_more_can_be_watched() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("a/b/c")).unwrap();
        let mut levels = 0;
        each_level(dir.path(), |_| {
            levels += 1;
            levels < 2
        });
        assert_eq!(levels, 2);
    }

    /// The folders that this process watches, by their number in the file system.
    #[cfg(target_os = "linux")]
    fn watched_by_the_system() -> Vec<u64> {
        let files = fs::read_dir("/proc/self/fdinfo").unwrap().flatten();
        let texts = files.filter_map(|file| fs::read_to_string(file.path()).ok());
        let numbers = texts.flat_map(|text| {
            let watches = text.lines().filter(|line| line.starts_with("inotify"));
            let numbers = watches.filter_map(|line| line.split("ino:").nth(1)?.split(' ').next());
            numbers
                .map(|number| u64::from_str_radix(number, 16).unwrap())
                .collect::<Vec<_>>()
        });
        numbers.collect()
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn the_system_is_asked_to_watch_the_shown_folders_only() {
        use std::os::unix::fs::MetadataExt;
        let (dir, _watch) = watched().await;
        fs::create_dir_all(dir.path().join("docs/guide")).unwrap();
        fs::create_dir_all(dir.path().join("target/debug")).unwrap();
        tokio::time::sleep(QUIET).await;
        let watched = watched_by_the_system();
        let is_watched =
            |folder: &str| watched.contains(&fs::metadata(dir.path().join(folder)).unwrap().ino());
        for shown in ["", "src", "docs", "docs/guide"] {
            assert!(is_watched(shown), "{shown} is not watched");
        }
        for hidden in ["node_modules", "node_modules/pkg", "target", "target/debug"] {
            assert!(!is_watched(hidden), "{hidden} is watched");
        }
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
