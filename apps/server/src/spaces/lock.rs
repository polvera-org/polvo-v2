use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

static AGENT_FILE_LOCKS: OnceLock<Mutex<HashMap<PathBuf, &'static Mutex<()>>>> = OnceLock::new();

/// Hold this while reading and then writing anything in `agents/`, `skills/` or `tasks/` of a space,
/// so that two writers cannot drop each other's change. There is one lock per space, and a thread that
/// holds it must not ask for it again. Lock order is always this lock, then the checkpoint lock of
/// the repository.
pub fn lock_agent_files(space_root: &Path) -> MutexGuard<'static, ()> {
    let canon = std::fs::canonicalize(space_root).unwrap_or_else(|_| space_root.to_path_buf());
    let lock = *AGENT_FILE_LOCKS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .entry(canon)
        .or_insert_with(|| Box::leak(Box::default()));
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
