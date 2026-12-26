use axum::Json;
use axum::extract::State;

use crate::http::folders::typed_folder;
use crate::http::helpers::{Space, blocking, build_space_detail, refuse_folder_in_a_project};
use crate::http::{ApiError, ApiResult, AppState};
use crate::spaces::git::{checkpoint_space, read_git_history};
use crate::spaces::schema::{bootstrap_space, load_and_validate_space, update_space_yaml};
use crate::types::{
    CreateOrOpenSpaceRequest, CreateThreadRequest, GitHistoryResponse, SpaceDetailResponse,
    ThreadInfo, UpdateSpaceRequest,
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
    space: Space,
    Json(req): Json<CreateThreadRequest>,
) -> ApiResult<ThreadInfo> {
    blocking(move || {
        // The files say who is an agent: one whose folder is new has no row yet.
        let agents = load_and_validate_space(&space.root, &space.id)
            .map_err(|e| ApiError::fixable("invalid_space", e))?
            .agents;
        let plain_id = req.agent_id.without_space(&space.id);
        if !agents.iter().any(|agent| agent.id == plain_id) {
            return Err(ApiError::not_found(
                "agent_not_found",
                format!("This space has no agent `{plain_id}`."),
            ));
        }
        let title = req.title.as_deref().unwrap_or("New conversation");
        // "Main" is the title of the main chat, and an agent has one.
        if title.trim() == "Main" {
            state.storage.main_thread(&space.id, &req.agent_id)
        } else {
            state.storage.create_thread(&space.id, &req.agent_id, title)
        }
        .map_err(ApiError::internal)
    })
    .await
    .map(Json)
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
