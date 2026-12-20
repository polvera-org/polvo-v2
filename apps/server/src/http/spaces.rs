use std::path::Path;

use axum::Json;
use axum::extract::{Path as AxumPath, State};

use crate::http::helpers::{Space, blocking, build_space_detail, find_space};
use crate::http::{ApiError, ApiResult, AppState};
use crate::spaces::git::{checkpoint_space, read_git_history};
use crate::spaces::schema::{bootstrap_space, load_and_validate_space, update_space_yaml};
use crate::types::{
    CreateOrOpenSpaceRequest, CreateThreadRequest, GitHistoryResponse, SpaceDetailResponse,
    SpaceId, ThreadInfo, UpdateSpaceRequest,
};

pub async fn create_or_open_space_handler(
    State(state): State<AppState>,
    Json(req): Json<CreateOrOpenSpaceRequest>,
) -> ApiResult<SpaceDetailResponse> {
    blocking(move || {
        let raw_path = Path::new(req.root_path.trim());
        if raw_path.as_os_str().is_empty() {
            return Err(ApiError::invalid("invalid_path", "root_path is required"));
        }
        std::fs::create_dir_all(raw_path).map_err(|e| ApiError::fixable("bootstrap_failed", e))?;
        let canon =
            std::fs::canonicalize(raw_path).map_err(|e| ApiError::invalid("invalid_path", e))?;
        refuse_folder_in_a_project(&state, &canon)?;
        if !canon.join("space.yaml").is_file() {
            bootstrap_space(&canon, req.name.as_deref().unwrap_or("New Space"))
                .map_err(|e| ApiError::fixable("bootstrap_failed", e))?;
        }
        let space = load_and_validate_space(&canon, &"pending".into())
            .map_err(|e| ApiError::fixable("invalid_space", e))?
            .space_yaml;

        let (rec, is_clone) = state
            .storage
            .register_or_open_space(
                &canon.to_string_lossy(),
                &space.id,
                &space.title,
                &space.main_agent,
                &space.default_model,
            )
            .map_err(ApiError::internal)?;
        if state
            .storage
            .list_threads(&rec.id)
            .is_ok_and(|threads| threads.is_empty())
        {
            let _ = state
                .storage
                .create_thread(&rec.id, &space.main_agent, "Main");
        }
        build_space_detail(&state, &rec.id, &canon, is_clone)
    })
    .await
    .map(Json)
}

/// Agents can write everything in a project, and Polvo trusts the Git config of a space.
fn refuse_folder_in_a_project(state: &AppState, folder: &Path) -> Result<(), ApiError> {
    for space in state.storage.list_spaces().map_err(ApiError::internal)? {
        let projects = state
            .storage
            .list_project_bindings(&space.id)
            .map_err(ApiError::internal)?;
        if let Some(project) = projects.iter().find(|p| folder.starts_with(&p.local_path)) {
            return Err(ApiError::fixable(
                "invalid_path",
                format!(
                    "This folder is inside the project {}. Choose a folder outside it.",
                    project.local_path
                ),
            ));
        }
    }
    Ok(())
}

pub async fn get_space_detail_handler(
    State(state): State<AppState>,
    space: Space,
) -> ApiResult<SpaceDetailResponse> {
    blocking(move || build_space_detail(&state, &space.id, &space.root, space.is_clone))
        .await
        .map(Json)
}

pub async fn update_space_handler(
    State(state): State<AppState>,
    space: Space,
    Json(req): Json<UpdateSpaceRequest>,
) -> ApiResult<SpaceDetailResponse> {
    blocking(move || {
        let yaml = update_space_yaml(
            &space.root,
            req.name.as_deref(),
            req.default_model.as_deref(),
            req.main_agent_id.as_ref(),
            req.network,
        )
        .map_err(|e| ApiError::fixable("invalid_space_update", e))?;
        let _ = state.storage.update_space_meta(
            &space.id,
            &yaml.title,
            &yaml.main_agent,
            &yaml.default_model,
        );
        let _ = checkpoint_space(
            &space.root,
            "user",
            "Update space settings",
            Some(&["space.yaml"]),
        );
        build_space_detail(&state, &space.id, &space.root, false)
    })
    .await
    .map(Json)
}

pub async fn create_thread_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<SpaceId>,
    Json(req): Json<CreateThreadRequest>,
) -> ApiResult<ThreadInfo> {
    find_space(&state, &space_id)?;
    let title = req.title.as_deref().unwrap_or("New conversation");
    let thread = state
        .storage
        .create_thread(&space_id, &req.agent_id, title)
        .map_err(ApiError::internal)?;
    Ok(Json(thread))
}

pub async fn space_history_handler(space: Space) -> ApiResult<GitHistoryResponse> {
    blocking(move || {
        let history = read_git_history(&space.root, &space.id, None, "space", 25)
            .map_err(|e| ApiError::failed("git_history_failed", e))?;
        Ok(history)
    })
    .await
    .map(Json)
}
