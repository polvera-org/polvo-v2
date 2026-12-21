use std::collections::BTreeMap;
use std::fs::canonicalize;
use std::path::Path;

use axum::Json;
use axum::extract::{Path as AxumPath, State};
use serde_json::{Value, json};

use crate::http::helpers::{Space, blocking, build_space_detail, find_space};
use crate::http::{ApiError, ApiResult, AppState};
use crate::runtime::crab::check_project_folder;
use crate::spaces::git::{
    ProjectRepoKind, checkpoint_space, detect_repo_kind, initialize_ordinary_folder_history,
    read_git_history,
};
use crate::spaces::schema::{ProjectYaml, slugify_id, write_project_yaml};
use crate::types::{
    API_VERSION, AttachProjectRequest, GitHistoryResponse, SpaceDetailResponse, SpaceId,
};

pub async fn attach_project_handler(
    State(state): State<AppState>,
    space: Space,
    Json(req): Json<AttachProjectRequest>,
) -> ApiResult<SpaceDetailResponse> {
    blocking(move || {
        let probe = detect_repo_kind(Path::new(&req.local_path))
            .map_err(|e| ApiError::fixable("project_attach_failed", e))?;
        check_project_folder(&state.data_dir, &probe.canonical_path)
            .map_err(|e| ApiError::fixable("project_attach_failed", e))?;
        // Agents can write everything in a project, and Polvo trusts the Git config of a space.
        let spaces = state.storage.list_spaces().map_err(ApiError::internal)?;
        for info in spaces {
            let root = find_space(&state, &info.id)?.root_path;
            if canonicalize(&root).is_ok_and(|root| root.starts_with(&probe.canonical_path)) {
                return Err(ApiError::fixable(
                    "project_attach_failed",
                    format!("This folder holds the space {root}. Attach a folder without a space."),
                ));
            }
        }
        let kind = match &probe.kind {
            ProjectRepoKind::GitRepo { .. } => "git_repo",
            ProjectRepoKind::Subfolder { .. } => "subfolder",
            ProjectRepoKind::OrdinaryFolder => {
                // Agents of that project could write the new Git config while Polvo commits.
                let around = state.storage.project_holding(&probe.canonical_path);
                if let Some(project) = around.map_err(ApiError::internal)? {
                    return Err(ApiError::fixable(
                        "project_attach_failed",
                        format!("This folder is inside the project {project} and has no Git of its own. Attach a folder that has Git, or one outside that project."),
                    ));
                }
                initialize_ordinary_folder_history(&probe.canonical_path)
                    .map_err(|e| ApiError::failed("git_init_failed", e))?;
                "ordinary_folder"
            }
        };

        let alias = req
            .alias
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                probe
                    .canonical_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("project")
                    .to_string()
            });
        let project_id = slugify_id(&alias);

        let proj_yaml = ProjectYaml {
            id: project_id.clone(),
            alias: alias.clone(),
            description: req.description.unwrap_or_default(),
            remote_url: probe.remote_url,
            extra: BTreeMap::new(),
        };

        write_project_yaml(&space.root, &proj_yaml).map_err(ApiError::internal)?;
        state
            .storage
            .upsert_project_binding(
                &space.id,
                &project_id,
                &alias,
                &probe.canonical_path.to_string_lossy(),
                kind,
            )
            .map_err(ApiError::internal)?;

        let proj_rel = format!("projects/{project_id}.yaml");
        let _ = checkpoint_space(
            &space.root,
            "user",
            &format!("Attach project {alias}"),
            Some(&[proj_rel.as_str()]),
        );
        build_space_detail(&state, &space.id, &space.root, false)
    })
    .await
    .map(Json)
}

pub async fn detach_project_handler(
    State(state): State<AppState>,
    AxumPath((space_id, project_id)): AxumPath<(SpaceId, String)>,
) -> Json<Value> {
    let _ = state.storage.delete_project_binding(&space_id, &project_id);
    Json(json!({ "v": API_VERSION, "detached": project_id }))
}

pub async fn project_history_handler(
    State(state): State<AppState>,
    AxumPath((space_id, project_id)): AxumPath<(SpaceId, String)>,
) -> ApiResult<GitHistoryResponse> {
    blocking(move || {
        let binding = state
            .storage
            .list_project_bindings(&space_id)
            .unwrap_or_default()
            .into_iter()
            .find(|b| b.project_id == project_id)
            .ok_or_else(|| ApiError::not_found("project_not_found", "Project binding not found"))?;
        let folder = binding.folder().ok_or_else(|| {
            ApiError::not_found("project_not_found", "The folder of the project is missing")
        })?;
        let history = read_git_history(&folder, &space_id, Some(&project_id), &binding.kind, 25)
            .map_err(|e| ApiError::failed("git_history_failed", e))?;
        Ok(history)
    })
    .await
    .map(Json)
}
