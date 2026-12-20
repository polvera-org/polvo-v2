use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use notify::event::{EventKind, ModifyKind};
use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::Notify;
use tokio::time::{Instant, sleep_until};
use tracing::warn;

use crate::spaces::fs::is_hidden;

const PAUSE: Duration = Duration::from_millis(500);

/// Watches the folders of a space until it is dropped. It follows no links.
pub struct FileWatch {
    changed: Arc<Notify>,
    next: Instant,
    /// `None` if the system refused to watch. Then no change is reported.
    _watcher: Option<RecommendedWatcher>,
}

impl FileWatch {
    /// Slow in a large folder on Linux, where each subfolder is added on its own.
    pub fn start(folders: Vec<PathBuf>) -> Self {
        let changed = Arc::new(Notify::new());
        let folders: Vec<PathBuf> = folders
            .iter()
            .filter_map(|f| f.canonicalize().ok())
            .collect();
        let watcher = watch(folders, changed.clone())
            .inspect_err(|err| warn!(error = %err, "Polvo cannot watch the files of a space"))
            .ok();
        Self {
            changed,
            next: Instant::now(),
            _watcher: watcher,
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

fn watch(folders: Vec<PathBuf>, changed: Arc<Notify>) -> notify::Result<RecommendedWatcher> {
    let roots = folders.clone();
    let report = move |event: notify::Result<Event>| {
        // After an error, changes may be missing.
        if event.map_or(true, |event| is_visible_change(&event, &roots)) {
            changed.notify_one();
        }
    };
    let config = Config::default().with_follow_symlinks(false);
    let mut watcher = RecommendedWatcher::new(report, config)?;
    for folder in &folders {
        if let Err(err) = watcher.watch(folder, RecursiveMode::Recursive) {
            warn!(error = %err, folder = %folder.display(), "Polvo cannot watch a folder");
        }
    }
    Ok(watcher)
}

/// Reading a file can change its times, which is metadata. Files shows no metadata.
fn is_visible_change(event: &Event, roots: &[PathBuf]) -> bool {
    let about_content = !matches!(
        event.kind,
        EventKind::Access(_) | EventKind::Modify(ModifyKind::Metadata(_))
    );
    event.need_rescan() || (about_content && event.paths.iter().any(|path| is_shown(path, roots)))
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
