use axum::Json;
use axum::extract::{Query, State};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::http::helpers::{Space, blocking};
use crate::http::{ApiError, ApiResult, AppState};
use crate::spaces::git::checkpoint_space;
use crate::types::{API_VERSION, SpaceId};
use crate::wiki::{apply_wiki_rename, normalize_wiki_rel, preview_rename};

#[derive(Debug, Deserialize)]
pub struct WikiRenameQuery {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Deserialize)]
pub struct WikiRenameRequest {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Serialize)]
pub struct WikiRenamePatch {
    path: String,
    expected_revision: String,
    updated_text: String,
}

#[derive(Debug, Serialize)]
pub struct WikiRenamePreviewResponse {
    v: u32,
    space_id: SpaceId,
    from: String,
    to: String,
    patches: Vec<WikiRenamePatch>,
}

pub async fn wiki_rename_preview_handler(
    space: Space,
    Query(query): Query<WikiRenameQuery>,
) -> ApiResult<WikiRenamePreviewResponse> {
    let normalize =
        |path| normalize_wiki_rel(path).map_err(|e| ApiError::invalid("invalid_wiki_path", e));
    let from = normalize(&query.from)?;
    let to = normalize(&query.to)?;
    let wiki = space.root.join("wiki");
    let (old, new) = (from.clone(), to.clone());
    let patches = blocking(move || {
        preview_rename(&wiki, &old, &new)
            .map_err(|e| ApiError::failed("wiki_rename_preview_failed", e))
    })
    .await?;
    Ok(Json(WikiRenamePreviewResponse {
        v: API_VERSION,
        space_id: space.id,
        from,
        to,
        patches: patches
            .into_iter()
            .map(|p| WikiRenamePatch {
                path: format!("wiki/{}", p.path),
                expected_revision: p.expected_revision,
                updated_text: p.updated_text,
            })
            .collect(),
    }))
}

pub async fn wiki_rename_apply_handler(
    State(state): State<AppState>,
    space: Space,
    Json(req): Json<WikiRenameRequest>,
) -> ApiResult<Value> {
    blocking(move || {
        let bindings = state.storage.project_folders(&space.id);
        let paths = apply_wiki_rename(&space.id, &space.root, &bindings, &req.from, &req.to)?;
        let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
        let _ = checkpoint_space(&space.root, "user", "Rename wiki note", Some(&refs));
        let _ = state
            .wiki_index
            .reindex_space(&space.id, &space.root.join("wiki"));
        Ok(json!({ "v": API_VERSION, "space_id": space.id, "paths": paths }))
    })
    .await
    .map(Json)
}
