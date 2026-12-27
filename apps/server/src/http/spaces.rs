use std::path::{Path, PathBuf};

use axum::Json;
use axum::extract::{Path as AxumPath, State};

use crate::http::folders::typed_folder;
use crate::http::helpers::{
    Space, blocking, build_space_detail, find_space, refuse_folder_in_a_project,
};
use crate::http::{ApiError, ApiResult, AppState};
use crate::spaces::agent_ids::load_with_agent_rows;
use crate::spaces::git::{checkpoint_space, read_git_history};
use crate::spaces::lock::lock_agent_files;
use crate::spaces::schema::{bootstrap_space, load_and_validate_space, update_space_yaml};
use crate::types::{
    AgentId, CreateOrOpenSpaceRequest, CreateThreadRequest, GitHistoryResponse,
    SpaceDetailResponse, SpaceId, ThreadInfo, UpdateSpaceRequest,
};

pub async fn create_or_open_space_handler(
    State(state): State<AppState>,
    Json(req): Json<CreateOrOpenSpaceRequest>,
) -> ApiResult<SpaceDetailResponse> {
    blocking(move || {
        let folder = typed_folder(&req.root_path)?;
        std::fs::create_dir_all(&folder).map_err(|e| ApiError::fixable("bootstrap_failed", e))?;
        let canon =
            std::fs::canonicalize(&folder).map_err(|e| ApiError::invalid("invalid_path", e))?;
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
            let _ = load_with_agent_rows(&state.storage, &canon, &rec.id);
            let _ = state
                .storage
                .create_thread(&rec.id, &space.main_agent, "Main");
        }
        build_space_detail(&state, &rec.id, &canon, is_clone)
    })
    .await
    .map(Json)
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
        // A rename writes the main agent too.
        let guard = lock_agent_files(&space.root);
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
        drop(guard);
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
    let space = find_space(&state, &space_id)?;
    blocking(move || {
        // A space without a folder has no files that say who its agents are.
        if !space.root_path.is_empty() {
            let root = PathBuf::from(space.root_path);
            refuse_folder_in_a_project(&state, &root.canonicalize().unwrap_or(root.clone()))?;
            refuse_unknown_agent(&state, &root, &space_id, &req.agent_id)?;
        } else if !(state.storage)
            .has_agent_row(&space_id, &req.agent_id)
            .map_err(ApiError::internal)?
        {
            let agent = (req.agent_id.clone(), req.agent_id.to_string());
            (state.storage)
                .sync_space_agents(&space_id, &[agent])
                .map_err(ApiError::internal)?;
        }
        let title = req.title.as_deref().unwrap_or("New conversation");
        // "Main" is the title of the main chat, and an agent has one.
        if title.trim() == "Main" {
            state.storage.main_thread(&space_id, &req.agent_id)
        } else {
            state.storage.create_thread(&space_id, &req.agent_id, title)
        }
        .map_err(ApiError::internal)
    })
    .await
    .map(Json)
}

/// The files say who is an agent: one whose folder is new gets its row here.
fn refuse_unknown_agent(
    state: &AppState,
    root: &Path,
    space_id: &SpaceId,
    id: &AgentId,
) -> Result<(), ApiError> {
    let loaded = load_with_agent_rows(&state.storage, root, space_id)
        .map_err(|e| ApiError::fixable("invalid_space", e))?;
    let id = id.without_space(space_id);
    if loaded.agents.iter().any(|agent| agent.id == id) {
        return Ok(());
    }
    let file = format!("agents/{id}/agent.yaml");
    let message = match loaded.diagnostics.iter().find(|item| item.file == file) {
        Some(item) => format!("The agent `{id}` cannot be loaded. {}", item.message),
        None => format!("This space has no agent `{id}`."),
    };
    Err(ApiError::not_found("agent_not_found", message))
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
