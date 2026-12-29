//! The folders of one chat on the host: its `/tmp`, its own Claude folder if it has one, the files
//! that the owner attached, and the pictures that its tools returned.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chrono::{TimeDelta, Utc};
use sandcrab_agent::media::{MAX_IMAGE_BASE64, image_dimensions, image_media_type};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;
use tracing::warn;

use crate::storage::Storage;
use crate::types::{ThreadId, ToolImage};

/// Where the sandbox has the attached files.
pub const GUEST_ATTACHMENTS: &str = "/workspace/attachments";

const TMP_KEPT: TimeDelta = TimeDelta::minutes(5);
const TMP: &str = "tmp";
const CLAUDE: &str = "chat-claude";

/// Held while a turn gets its `/tmp` or its Claude folder and while idle ones are removed, so a turn
/// that starts never loses its folder.
static TMP_FOLDERS: Mutex<()> = Mutex::new(());

pub fn attachments(data_dir: &Path, thread_id: &ThreadId) -> PathBuf {
    data_dir.join("attachments").join(thread_id.as_str())
}

/// No sandbox mounts it: only the chat shows these.
pub fn tool_images(data_dir: &Path, thread_id: &ThreadId) -> PathBuf {
    data_dir.join("tool-images").join(thread_id.as_str())
}

/// Keeps a picture that a tool returned, so the chat still shows it when the agent's file is gone.
/// Its bytes say what it is, never the agent. Anything but a whole PNG, JPEG, GIF or WebP is left out.
pub fn keep_tool_image(data_dir: &Path, thread_id: &ThreadId, base64: &str) -> Option<ToolImage> {
    if base64.len() > MAX_IMAGE_BASE64 {
        return None;
    }
    let bytes = STANDARD.decode(base64).ok()?;
    let extension = match image_media_type(&bytes)? {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        _ => return None,
    };
    let (width, height) = image_dimensions(&bytes).ok()?;
    if width == 0 || height == 0 {
        return None;
    }
    // The same picture gets the same name, so it is kept once.
    let hash = hex::encode(Sha256::digest(&bytes));
    let name = format!("{}.{extension}", &hash[..32]);
    if let Err(err) = save_once(&tool_images(data_dir, thread_id), &name, &bytes) {
        warn!(%thread_id, error = %err, "a picture of a tool is not kept");
        return None;
    }
    Some(ToolImage {
        name,
        width,
        height,
    })
}

fn save_once(folder: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let path = folder.join(name);
    if path.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(folder)?;
    let mut part = NamedTempFile::new_in(folder)?;
    part.write_all(bytes)?;
    part.persist(path)?;
    Ok(())
}

/// The `/tmp` of a chat. Its run must be in the database, or the folder counts as idle.
pub fn create_tmp(data_dir: &Path, thread_id: &ThreadId) -> io::Result<PathBuf> {
    create(tmp(data_dir, thread_id))
}

/// Where Claude Code keeps the sessions and settings of a chat that does not share them. It is
/// removed with the `/tmp` of the chat.
pub fn create_claude_folder(data_dir: &Path, thread_id: &ThreadId) -> io::Result<PathBuf> {
    create(claude_folder(data_dir, thread_id))
}

pub fn tmp(data_dir: &Path, thread_id: &ThreadId) -> PathBuf {
    data_dir.join(TMP).join(thread_id.as_str())
}

pub fn claude_folder(data_dir: &Path, thread_id: &ThreadId) -> PathBuf {
    data_dir.join(CLAUDE).join(thread_id.as_str())
}

fn create(folder: PathBuf) -> io::Result<PathBuf> {
    let _held = TMP_FOLDERS.lock().unwrap_or_else(PoisonError::into_inner);
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// Removes the `/tmp` and the Claude folder of every chat whose last turn ended more than 5 minutes
/// ago.
pub fn remove_idle_tmp(data_dir: &Path, storage: &Storage) {
    let folders = [TMP, CLAUDE].map(|name| std::fs::read_dir(data_dir.join(name)));
    for folder in folders.into_iter().flatten().flatten().flatten() {
        let thread_id = ThreadId::from(folder.file_name().to_string_lossy());
        let _held = TMP_FOLDERS.lock().unwrap_or_else(PoisonError::into_inner);
        let removed = match storage.has_run_since(&thread_id, Utc::now() - TMP_KEPT) {
            Ok(true) => continue,
            Ok(false) => std::fs::remove_dir_all(folder.path()).map_err(Into::into),
            Err(err) => Err(err),
        };
        if let Err(err) = removed {
            warn!(%thread_id, error = %err, "a folder of an idle chat is not removed");
        }
    }
}
