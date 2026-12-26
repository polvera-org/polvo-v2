use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use axum::extract::{FromRequestParts, RawPathParams};
use axum::http::request::Parts;

use crate::http::{ApiError, AppState};
use crate::spaces::git::current_branch;
use crate::spaces::schema::load_and_validate_space;
use crate::spaces::task_changes::note_task_changes;
use crate::types::{
    API_VERSION, AgentId, ProjectBinding, ProjectBindingInfo, SpaceDetailResponse, SpaceId,
    SpaceRecord, TaskId,
};

/// The space named by `{space_id}` in the route. A handler that takes one runs only if the
/// space exists and has a folder.
pub struct Space {
    pub id: SpaceId,
    pub root: PathBuf,
    pub is_clone: bool,
}

impl FromRequestParts<AppState> for Space {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let params = RawPathParams::from_request_parts(parts, state)
            .await
            .map_err(|e| ApiError::invalid("invalid_path", e))?;
        let space_id = params.iter().find(|(name, _)| *name == "space_id");
        let rec = find_space(state, &space_id.map_or("", |(_, id)| id).into())?;
        if rec.root_path.is_empty() {
            return Err(ApiError::invalid(
                "not_git_space",
                "Space is not backed by a Git space directory",
            ));
        }
        let root = PathBuf::from(rec.root_path);
        // A space from before this check can be in a project.
        refuse_folder_in_a_project(state, &root.canonicalize().unwrap_or(root.clone()))?;
        Ok(Self {
            id: rec.id,
            root,
            is_clone: rec.is_clone,
        })
    }
}

/// Agents can write everything in a project, and Polvo trusts the files and Git config of a space.
pub(super) fn refuse_folder_in_a_project(state: &AppState, folder: &Path) -> Result<(), ApiError> {
    let projects = state
        .storage
        .projects_overlapping(folder)
        .map_err(ApiError::internal)?;
    match projects.first() {
        None => Ok(()),
        Some(project) => Err(ApiError::fixable(
            "space_in_a_project",
            format!(
                "The folder {} is inside the project {}, or holds it, so agents of that project could change it. Move the space out of the project, or detach the project.",
                folder.display(),
                project.display()
            ),
        )),
    }
}

/// Runs git and file work on a thread that may wait, so other requests do not wait with it.
pub(super) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(ApiError::internal)?
}

/// Writes down which tasks changed their status since the last call, and raises the event of each
/// that is now done. `by_owner` holds the tasks that the owner has just changed. The caller holds
/// `lock_agent_files`.
pub(super) fn note_tasks(state: &AppState, space: &Space, by_owner: &BTreeSet<TaskId>) {
    let done = note_task_changes(&state.storage, &space.id, &space.root, by_owner);
    state.turns.tasks_done(&space.id, &done);
}

pub(super) fn find_space(state: &AppState, space_id: &SpaceId) -> Result<SpaceRecord, ApiError> {
    state
        .storage
        .get_space(space_id)
        .map_err(|_| ApiError::internal("Failed to look up space"))?
        .ok_or_else(|| ApiError::not_found("space_not_found", "Space not found"))
}

fn resolve_project_bindings(
    projects_yaml: &[crate::spaces::schema::ProjectYaml],
    bindings: Vec<ProjectBinding>,
) -> (Vec<ProjectBindingInfo>, Vec<String>) {
    let mut missing_bindings = Vec::new();
    let mut projects = Vec::new();
    for py in projects_yaml {
        if let Some(binding) = bindings.iter().find(|b| b.project_id == py.id) {
            let folder = binding.folder();
            let hint = folder.is_none().then(|| {
                format!(
                    "Project '{}' has no folder on this machine, or a link replaced its folder; add it again with the same alias.",
                    py.alias
                )
            });
            missing_bindings.extend(hint.clone());
            projects.push(ProjectBindingInfo {
                id: py.id.clone(),
                alias: binding.alias.clone(),
                description: py.description.clone(),
                remote_url: py.remote_url.clone(),
                bound: folder.is_some(),
                kind: binding.kind.clone(),
                path: Some(binding.local_path.clone()),
                branch: folder.map(|folder| current_branch(&folder)),
                missing_hint: hint,
            });
        } else {
            let hint = format!(
                "Project '{}' has no folder on this machine; add its folder with the same alias.",
                py.alias
            );
            missing_bindings.push(hint.clone());
            projects.push(ProjectBindingInfo {
                id: py.id.clone(),
                alias: py.alias.clone(),
                description: py.description.clone(),
                remote_url: py.remote_url.clone(),
                bound: false,
                kind: "unbound".to_string(),
                path: None,
                branch: None,
                missing_hint: Some(hint),
            });
        }
    }
    (projects, missing_bindings)
}

pub(super) fn build_space_detail(
    state: &AppState,
    space_id: &SpaceId,
    root: &Path,
    is_clone: bool,
) -> Result<SpaceDetailResponse, ApiError> {
    let loaded = load_and_validate_space(root, space_id)
        .map_err(|e| ApiError::fixable("invalid_space", e))?;

    let agent_pairs: Vec<(AgentId, String)> = loaded
        .agents
        .iter()
        .map(|a| (a.id.clone(), a.name.clone()))
        .collect();
    let _ = state.storage.sync_space_agents(space_id, &agent_pairs);
    let mut agents = loaded.agents;
    crate::spaces::profiles::attach_profile_ids(&state.storage, space_id, &mut agents);
    let memberships =
        crate::spaces::profiles::memberships_for_space(&state.storage, space_id, &agents);

    let threads = state.storage.list_threads(space_id).unwrap_or_default();
    let bindings = state
        .storage
        .list_project_bindings(space_id)
        .unwrap_or_default();
    let (projects, missing_bindings) = resolve_project_bindings(&loaded.projects, bindings);

    Ok(SpaceDetailResponse {
        v: API_VERSION,
        id: space_id.clone(),
        portable_id: loaded.space_yaml.id,
        name: loaded.space_yaml.title,
        main_agent_id: loaded.space_yaml.main_agent,
        default_model: loaded.space_yaml.default_model,
        network: loaded.space_yaml.network,
        is_clone,
        agents,
        memberships,
        threads,
        projects,
        repairs: loaded.repairs,
        diagnostics: loaded.diagnostics,
        missing_bindings,
    })
}
