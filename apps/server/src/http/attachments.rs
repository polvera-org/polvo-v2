use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use axum::Json;
use axum::body::Body;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;
use tokio::io::AsyncWriteExt;

use crate::chat_folders::{GUEST_ATTACHMENTS, attachments, tool_images};
use crate::http::{ApiError, ApiResult, AppState};
use crate::types::{API_VERSION, SpaceId, ThreadId};

#[derive(Deserialize)]
pub(super) struct AttachQuery {
    name: String,
}

#[derive(Serialize)]
pub(super) struct Attachment {
    v: u32,
    name: String,
    /// Where the agent finds it.
    path: String,
}

/// Saves the body as a file for the agent of the chat. It never replaces an earlier file.
pub(super) async fn attach_file_handler(
    State(state): State<AppState>,
    UrlPath((space_id, thread_id)): UrlPath<(SpaceId, ThreadId)>,
    Query(query): Query<AttachQuery>,
    body: Body,
) -> ApiResult<Attachment> {
    check_thread(&state, &space_id, &thread_id)?;
    let name = plain_name(&query.name)
        .ok_or_else(|| ApiError::invalid("invalid_name", "The file has no name"))?;
    let failed = |err: std::io::Error| {
        ApiError::failed("attach_failed", format!("{name} was not saved: {err}"))
    };

    let folder = attachments(&state.data_dir, &thread_id);
    std::fs::create_dir_all(&folder).map_err(failed)?;
    // Dropping it removes the file, also when the browser goes away in the middle.
    let part = NamedTempFile::new_in(&folder).map_err(failed)?;
    let mut file = tokio::fs::File::from_std(part.reopen().map_err(failed)?);
    let mut body = body.into_data_stream();
    while let Some(bytes) = body.next().await {
        let bytes = bytes.map_err(|err| failed(std::io::Error::other(err)))?;
        file.write_all(&bytes).await.map_err(failed)?;
    }
    file.flush().await.map_err(failed)?;

    let name = save_as_new(part, &folder, &name).map_err(failed)?;
    Ok(Json(Attachment {
        v: API_VERSION,
        path: format!("{GUEST_ATTACHMENTS}/{name}"),
        name,
    }))
}

/// The pictures the chat shows. Not SVG: it can run scripts. Other files never reach the browser.
const PICTURES: [(&str, &str); 5] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
];

/// An attached picture, for the chat to show it.
pub(super) async fn read_picture_handler(
    State(state): State<AppState>,
    UrlPath((space_id, thread_id, name)): UrlPath<(SpaceId, ThreadId, String)>,
) -> Result<Response, ApiError> {
    check_thread(&state, &space_id, &thread_id)?;
    picture(&attachments(&state.data_dir, &thread_id), &name).await
}

/// A picture that a tool of the chat returned.
pub(super) async fn read_tool_image_handler(
    State(state): State<AppState>,
    UrlPath((space_id, thread_id, name)): UrlPath<(SpaceId, ThreadId, String)>,
) -> Result<Response, ApiError> {
    check_thread(&state, &space_id, &thread_id)?;
    picture(&tool_images(&state.data_dir, &thread_id), &name).await
}

/// A picture in a folder of the chat.
async fn picture(folder: &Path, name: &str) -> Result<Response, ApiError> {
    let not_found = || ApiError::not_found("attachment_not_found", "No such picture in this chat");
    let extension = Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase());
    let mime = PICTURES
        .iter()
        .find(|(known, _)| extension.as_deref() == Some(*known))
        .map(|(_, mime)| *mime);
    // Only names that this server gave: nothing that leaves the folder.
    let (Some(mime), true) = (mime, plain_name(name).as_deref() == Some(name)) else {
        return Err(not_found());
    };
    let bytes = match tokio::fs::read(folder.join(name)).await {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == ErrorKind::NotFound => return Err(not_found()),
        Err(err) => return Err(ApiError::internal(err)),
    };
    Ok((
        [
            (header::CONTENT_TYPE, mime),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            // Opened on its own, it runs nothing and has no access to Polvo.
            (header::CONTENT_SECURITY_POLICY, "sandbox"),
            // A name is never given to other bytes.
            (
                header::CACHE_CONTROL,
                "private, max-age=31536000, immutable",
            ),
        ],
        bytes,
    )
        .into_response())
}

fn check_thread(
    state: &AppState,
    space_id: &SpaceId,
    thread_id: &ThreadId,
) -> Result<(), ApiError> {
    let threads = state
        .storage
        .list_threads(space_id)
        .map_err(ApiError::internal)?;
    if !threads.iter().any(|thread| &thread.id == thread_id) {
        return Err(ApiError::not_found(
            "thread_not_found",
            "Thread not found in this space",
        ));
    }
    Ok(())
}

/// The name without characters that need quotes in a shell or a Markdown link. Screenshots of
/// macOS have a space in their name that is not the usual one, so agents would mistype it.
fn plain_name(name: &str) -> Option<String> {
    let last = name.rsplit(['/', '\\']).next()?.trim();
    let plain = |c: char| {
        if c.is_alphanumeric() || "._-".contains(c) {
            c
        } else {
            '-'
        }
    };
    let name: String = last.chars().map(plain).collect();
    (!name.trim_matches('.').is_empty()).then_some(name)
}

/// Gives the file its name, with a number if an earlier one has it.
fn save_as_new(mut part: NamedTempFile, folder: &Path, name: &str) -> std::io::Result<String> {
    let path = PathBuf::from(name);
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let extension = path
        .extension()
        .map_or(String::new(), |e| format!(".{}", e.to_string_lossy()));
    let mut tried = name.to_string();
    for number in 2.. {
        match part.persist_noclobber(folder.join(&tried)) {
            Ok(_) => return Ok(tried),
            Err(err) if err.error.kind() == ErrorKind::AlreadyExists => part = err.file,
            Err(err) => return Err(err.error),
        }
        tried = format!("{stem}-{number}{extension}");
    }
    unreachable!("some number is free")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_needs_no_quotes() {
        for (name, expected) in [
            ("report.pdf", Some("report.pdf")),
            (
                "Screenshot 2026-12-21 at 3.04\u{202f}PM.png",
                Some("Screenshot-2026-12-21-at-3.04-PM.png"),
            ),
            ("../../etc/passwd", Some("passwd")),
            ("C:\\files\\a (1).txt", Some("a--1-.txt")),
            ("relatório.md", Some("relatório.md")),
            (".env", Some(".env")),
            ("..", None),
            ("a/", None),
        ] {
            assert_eq!(plain_name(name).as_deref(), expected, "{name}");
        }
    }
}
