use std::path::{Path, PathBuf};

use axum::extract::{FromRequestParts, RawPathParams};
use axum::http::request::Parts;

use crate::http::{ApiError, AppState};
use crate::spaces::git::read_git_history;
use crate::spaces::schema::load_and_validate_space;
use crate::types::{
    API_VERSION, AgentId, ProjectBinding, ProjectBindingInfo, SpaceDetailResponse, SpaceId,
    SpaceRecord, WikiIndexSummary,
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
        Ok(Self {
            id: rec.id,
            root: rec.root_path.into(),
            is_clone: rec.is_clone,
        })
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

pub(super) fn find_space(state: &AppState, space_id: &SpaceId) -> Result<SpaceRecord, ApiError> {
    state
        .storage
        .get_space(space_id)
        .map_err(|_| ApiError::internal("Failed to look up space"))?
        .ok_or_else(|| ApiError::not_found("space_not_found", "Space not found"))
}

fn resolve_project_bindings(
    space_id: &SpaceId,
    projects_yaml: &[crate::spaces::schema::ProjectYaml],
    bindings: Vec<ProjectBinding>,
) -> (Vec<ProjectBindingInfo>, Vec<String>) {
    let mut missing_bindings = Vec::new();
    let mut projects = Vec::new();
    for py in projects_yaml {
        if let Some(binding) = bindings.iter().find(|b| b.project_id == py.id) {
            let p = PathBuf::from(&binding.local_path);
            let exists = p.is_dir();
            let (branch, dirty_count) = if exists {
                read_git_history(&p, space_id, Some(&py.id), &binding.kind, 1)
                    .map(|h| (Some(h.branch), h.dirty_count))
                    .unwrap_or((None, 0))
            } else {
                (None, 0)
            };
            let hint = if !exists {
                let h = format!(
                    "Project '{}' path is missing on this machine; re-attach it in Settings -> Space.",
                    py.alias
                );
                missing_bindings.push(h.clone());
                Some(h)
            } else {
                None
            };
            projects.push(ProjectBindingInfo {
                id: py.id.clone(),
                alias: binding.alias.clone(),
                description: py.description.clone(),
                remote_url: py.remote_url.clone(),
                bound: exists,
                kind: binding.kind.clone(),
                branch,
                dirty_count,
                missing_hint: hint,
            });
        } else {
            let hint = format!(
                "Project '{}' is not bound locally; attach its folder in Settings -> Space.",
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
                branch: None,
                dirty_count: 0,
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
    let (projects, missing_bindings) =
        resolve_project_bindings(space_id, &loaded.projects, bindings);

    let wiki_index = state
        .wiki_index
        .reindex_space(space_id, &root.join("wiki"))
        .unwrap_or(WikiIndexSummary {
            backend: "unavailable".to_string(),
            status: "unavailable".to_string(),
            note_count: 0,
            last_indexed_at: None,
            last_error: Some("Wiki index unavailable".to_string()),
        });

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
        wiki_index,
        repairs: loaded.repairs,
        diagnostics: loaded.diagnostics,
        missing_bindings,
    })
}
