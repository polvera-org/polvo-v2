//! The folders of one chat on the host: its `/tmp`, and the files that the owner attached.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use chrono::{TimeDelta, Utc};
use tracing::warn;

use crate::storage::Storage;
use crate::types::ThreadId;

/// Where the sandbox has the attached files.
pub const GUEST_ATTACHMENTS: &str = "/workspace/attachments";

const TMP_KEPT: TimeDelta = TimeDelta::minutes(5);

/// Held while a turn gets its `/tmp` and while idle ones are removed, so a turn that starts never
/// loses its folder.
static TMP_FOLDERS: Mutex<()> = Mutex::new(());

pub fn attachments(data_dir: &Path, thread_id: &ThreadId) -> PathBuf {
    data_dir.join("attachments").join(thread_id.as_str())
}

/// The `/tmp` of a chat. Its run must be in the database, or the folder counts as idle.
pub fn create_tmp(data_dir: &Path, thread_id: &ThreadId) -> io::Result<PathBuf> {
    let _held = TMP_FOLDERS.lock().unwrap_or_else(PoisonError::into_inner);
    let folder = data_dir.join("tmp").join(thread_id.as_str());
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// Removes the `/tmp` of every chat whose last turn ended more than 5 minutes ago.
pub fn remove_idle_tmp(data_dir: &Path, storage: &Storage) {
    let Ok(folders) = std::fs::read_dir(data_dir.join("tmp")) else {
        return;
    };
    for folder in folders.flatten() {
        let thread_id = ThreadId::from(folder.file_name().to_string_lossy());
        let _held = TMP_FOLDERS.lock().unwrap_or_else(PoisonError::into_inner);
        let removed = match storage.has_run_since(&thread_id, Utc::now() - TMP_KEPT) {
            Ok(true) => continue,
            Ok(false) => std::fs::remove_dir_all(folder.path()).map_err(Into::into),
            Err(err) => Err(err),
        };
        if let Err(err) = removed {
            warn!(%thread_id, error = %err, "the /tmp of an idle chat is not removed");
        }
    }
}
