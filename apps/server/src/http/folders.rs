use std::path::{Path, PathBuf};

use axum::Json;
use axum::extract::Query;
use directories::BaseDirs;
use serde::Deserialize;

use crate::http::helpers::blocking;
use crate::http::{ApiError, ApiResult};
use crate::types::{API_VERSION, FolderEntry, FolderListResponse};

#[derive(Debug, Deserialize)]
pub struct FolderQuery {
    pub path: Option<String>,
}

/// Lists the folders in `path`, or in the home folder, so the owner can pick one without typing it.
/// A path that does not exist yet lists its nearest existing parent.
pub async fn list_folders_handler(
    Query(query): Query<FolderQuery>,
) -> ApiResult<FolderListResponse> {
    blocking(move || {
        let asked = match query.path.as_deref().map(str::trim) {
            Some(path) if !path.is_empty() => PathBuf::from(path),
            _ => home()?,
        };
        if !asked.is_absolute() {
            return Err(ApiError::invalid(
                "invalid_path",
                "The path must be absolute",
            ));
        }
        let folder = nearest_folder(&asked)
            .ok_or_else(|| ApiError::fixable("invalid_path", "No folder of this path exists"))?;
        let mut folders: Vec<FolderEntry> = std::fs::read_dir(&folder)
            .map_err(|e| ApiError::fixable("invalid_path", e))?
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                (!name.starts_with('.')).then(|| FolderEntry {
                    name,
                    path: entry.path().to_string_lossy().into_owned(),
                })
            })
            .collect();
        folders.sort_by_key(|f| f.name.to_lowercase());
        Ok(FolderListResponse {
            v: API_VERSION,
            path: folder.to_string_lossy().into_owned(),
            parent: folder
                .parent()
                .map(|parent| parent.to_string_lossy().into_owned()),
            folders,
        })
    })
    .await
    .map(Json)
}

fn home() -> Result<PathBuf, ApiError> {
    BaseDirs::new()
        .map(|dirs| dirs.home_dir().to_path_buf())
        .ok_or_else(|| ApiError::internal("Failed to find the home folder"))
}

fn nearest_folder(path: &Path) -> Option<PathBuf> {
    path.ancestors().find(|p| p.is_dir()).map(Path::to_path_buf)
}
