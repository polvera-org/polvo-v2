use std::collections::BTreeMap;
use std::fs::canonicalize;
use std::path::PathBuf;

use axum::Json;
use axum::extract::{Path as AxumPath, State};
use serde_json::{Value, json};

use crate::http::folders::typed_folder;
use crate::http::helpers::{
    Space, blocking, build_space_detail, find_space, refuse_folder_in_a_project,
};
use crate::http::{ApiError, ApiResult, AppState};
use crate::runtime::crab::check_project_folder;
use crate::spaces::git::{
    ProjectRepoKind, checkpoint_space, detect_repo_kind, initialize_ordinary_folder_history,
    read_git_history,
};
use crate::spaces::schema::{
    ProjectYaml, delete_project_yaml, slug_of, slugify_id, write_project_yaml,
};
use crate::types::{
    API_VERSION, AttachProjectRequest, GitHistoryResponse, SpaceDetailResponse, SpaceId,
};

pub async fn attach_project_handler(
    State(state): State<AppState>,
    space: Space,
    Json(req): Json<AttachProjectRequest>,
) -> ApiResult<SpaceDetailResponse> {
    blocking(move || {
        let probe = detect_repo_kind(&typed_folder(&req.local_path)?)
            .map_err(|e| ApiError::fixable("project_attach_failed", e))?;
        check_project_folder(&state.data_dir, &probe.canonical_path)
            .map_err(|e| ApiError::fixable("project_attach_failed", e))?;
        // Agents can write everything in a project. Polvo trusts the Git config of a space and of
        // a project, and mounts each project on its own.
        let folder = &probe.canonical_path;
        let projects = state
            .storage
            .projects_overlapping(folder)
            .map_err(ApiError::internal)?;
        if let Some(project) = projects.iter().find(|project| *project != folder) {
            return Err(ApiError::fixable(
                "project_attach_failed",
                format!(
                    "This folder is inside the project {}, or holds it. Attach a folder outside every other project.",
                    project.display()
                ),
            ));
        }
        let spaces = state.storage.list_spaces().map_err(ApiError::internal)?;
        for info in spaces {
            let root = find_space(&state, &info.id)?.root_path;
            let nested = |root: PathBuf| root.starts_with(folder) || folder.starts_with(root);
            if canonicalize(&root).is_ok_and(nested) {
                return Err(ApiError::fixable(
                    "project_attach_failed",
                    format!("This folder is inside the space {root}, or holds it. Attach a folder outside every space."),
                ));
            }
        }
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
        // The page takes the end of the typed path, which can be a place and not a name.
        if matches!(alias.as_str(), "." | ".." | "~") {
            return Err(ApiError::fixable(
                "project_attach_failed",
                format!("'{alias}' cannot be the alias of a project. Choose another alias."),
            ));
        }
        // Agents know a project by its alias. Its folder can change only once the old one is gone.
        let slug = slug_of(&alias);
        let bindings = state
            .storage
            .list_project_bindings(&space.id)
            .map_err(ApiError::internal)?;
        let taken = bindings.iter().find(|project| {
            (project.alias == alias || slug.as_ref() == Some(&project.project_id))
                && project.folder().is_some_and(|other| other != *folder)
        });
        if let Some(project) = taken {
            return Err(ApiError::fixable(
                "project_attach_failed",
                format!(
                    "The alias '{}' is taken by the project {}. Choose another alias.",
                    project.alias, project.local_path
                ),
            ));
        }
        let kind = match &probe.kind {
            ProjectRepoKind::GitRepo { .. } => "git_repo",
            ProjectRepoKind::Subfolder { .. } => "subfolder",
            ProjectRepoKind::OrdinaryFolder => {
                initialize_ordinary_folder_history(&probe.canonical_path)
                    .map_err(|e| ApiError::failed("git_init_failed", e))?;
                "ordinary_folder"
            }
        };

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

/// Takes a project out of the space. Its folder, files and history stay as they are.
pub async fn remove_project_handler(
    State(state): State<AppState>,
    AxumPath((space_id, project_id)): AxumPath<(SpaceId, String)>,
) -> ApiResult<Value> {
    blocking(move || {
        // Not the `Space` extractor: this must also work while the space is inside the project,
        // because removing the project is a way out of that.
        let root = PathBuf::from(find_space(&state, &space_id)?.root_path);
        let removed = if root.as_os_str().is_empty() {
            None
        } else {
            delete_project_yaml(&root, &project_id)
                .map_err(|e| ApiError::failed("project_remove_failed", e))?
        };
        state
            .storage
            .delete_project_binding(&space_id, &project_id)
            .map_err(ApiError::internal)?;
        let folder = root.canonicalize().unwrap_or(root.clone());
        if let Some(path) = removed
            && refuse_folder_in_a_project(&state, &folder).is_ok()
        {
            let message = format!("Remove project {project_id}");
            let _ = checkpoint_space(&root, "user", &message, Some(&[path.as_str()]));
        }
        Ok(json!({ "v": API_VERSION, "detached": project_id }))
    })
    .await
    .map(Json)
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
