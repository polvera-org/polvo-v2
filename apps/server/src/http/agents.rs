use axum::Json;
use axum::extract::{Path as AxumPath, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};

use crate::http::helpers::{load_space_root, map_fs_error};
use crate::http::{AppState, authenticate, error_response};
use crate::spaces::create_agent::record_main_delegation;
use crate::spaces::fs::SpaceFsError;
use crate::spaces::git::checkpoint_space;
use crate::spaces::lock::lock_agent_files;
use crate::spaces::schema::{
    AgentYaml, atomic_write, delete_agent_dir, load_and_validate_space, sha256_hex,
    stage_and_publish_agent,
};
use crate::types::{
    API_VERSION, ApiErrorEnvelope, CreateAgentRequest, RetryPolicy, UpdateAgentRequest,
};

pub async fn create_agent_handler(
    State(state): State<AppState>,
    AxumPath(space_id): AxumPath<String>,
    headers: HeaderMap,
    uri: Uri,
    Json(req): Json<CreateAgentRequest>,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };

    let _guard = lock_agent_files(&root);
    let agent = match stage_and_publish_agent(&root, &space_id, &req) {
        Ok(a) => a,
        Err(e) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                ApiErrorEnvelope::new(
                    "create_agent_failed",
                    e.to_string(),
                    RetryPolicy::AfterChange,
                ),
            );
        }
    };

    let _ = state
        .storage
        .sync_space_agents(&space_id, &[(agent.id.clone(), agent.name.clone())]);
    let main_id = load_and_validate_space(&root, &space_id)
        .ok()
        .map(|loaded| loaded.space_yaml.main_agent)
        .unwrap_or_else(|| "polvo".to_string());
    let _ = record_main_delegation(&root, &main_id, &agent.id);
    let agent_rel = format!("agents/{}", agent.id);
    let main_yaml = format!("agents/{main_id}/agent.yaml");
    let _ = checkpoint_space(
        &root,
        "user",
        &format!("Add agent {}", agent.name),
        Some(&[agent_rel.as_str(), main_yaml.as_str()]),
    );

    match load_and_validate_space(&root, &space_id) {
        Ok(loaded) => match loaded.agents.into_iter().find(|a| a.id == agent.id) {
            Some(detail) => (StatusCode::OK, Json(detail)).into_response(),
            None => (StatusCode::OK, Json(agent)).into_response(),
        },
        Err(_) => (StatusCode::OK, Json(agent)).into_response(),
    }
}

fn harness_for_provider(provider: &str) -> String {
    match provider {
        "claude" => "claude".to_string(),
        "antigravity" => "antigravity".to_string(),
        _ => "crab".to_string(),
    }
}

fn infer_harness_from_account(state: &AppState, ay: &mut AgentYaml) {
    if let Some(alias) = ay.account_alias.as_deref()
        && let Ok(Some((provider, _, _))) = state.storage.get_provider_account_secret(Some(alias))
    {
        ay.harness = harness_for_provider(&provider);
    }
    for fallback in &mut ay.fallbacks {
        if let Some(alias) = fallback.account_alias.as_deref()
            && let Ok(Some((provider, _, _))) =
                state.storage.get_provider_account_secret(Some(alias))
        {
            fallback.harness = harness_for_provider(&provider);
        }
    }
}

fn apply_agent_yaml_patch(ay: &mut AgentYaml, req: UpdateAgentRequest) {
    if let Some(v) = req.name {
        if !v.trim().is_empty() {
            ay.name = v.trim().to_string();
        }
    }
    if let Some(v) = req.role {
        ay.role = v;
    }
    if let Some(v) = req.color {
        ay.color = v;
    }
    if let Some(v) = req.shape {
        ay.shape = v;
    }
    if let Some(v) = req.avatar {
        ay.avatar = v;
    }
    if let Some(v) = req.model {
        ay.model = v;
    }
    if let Some(v) = req.use_default_model {
        ay.use_default_model = v;
    }
    if let Some(v) = req.account_alias {
        ay.account_alias = v;
    }
    if let Some(v) = req.harness {
        ay.harness = crate::runtime::acp::normalize_harness(&v);
    }
    if let Some(v) = req.fallbacks {
        ay.fallbacks = crate::spaces::schema::cap_fallbacks(v);
    }
    if let Some(v) = req.skills {
        ay.skills = v;
    }
    if let Some(v) = req.projects {
        ay.projects = v;
    }
    if let Some(v) = req.delegates {
        ay.delegates = v;
    }
    if let Some(v) = req.credential_aliases {
        ay.credential_aliases = v;
    }
}

pub async fn update_agent_handler(
    State(state): State<AppState>,
    AxumPath((space_id, agent_id)): AxumPath<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
    Json(req): Json<UpdateAgentRequest>,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };

    let agent_dir = root.join("agents").join(&agent_id);
    let yaml_path = agent_dir.join("agent.yaml");
    let soul_path = agent_dir.join("SOUL.md");
    if !yaml_path.is_file() {
        return error_response(
            StatusCode::NOT_FOUND,
            ApiErrorEnvelope::new(
                "agent_not_found",
                "Agent not found in space",
                RetryPolicy::Never,
            ),
        );
    }

    let guard = lock_agent_files(&root);
    let yaml_bytes = match std::fs::read(&yaml_path) {
        Ok(b) => b,
        Err(e) => return map_fs_error(SpaceFsError::Io(e)),
    };
    let current_yaml_rev = sha256_hex(&yaml_bytes);
    if let Some(exp) = &req.expected_yaml_revision {
        if exp != &current_yaml_rev {
            return map_fs_error(SpaceFsError::RevisionConflict {
                current_revision: current_yaml_rev,
                current_text: Some(String::from_utf8_lossy(&yaml_bytes).to_string()),
            });
        }
    }

    if let Some(new_soul) = &req.soul {
        let current_soul_bytes = std::fs::read(&soul_path).unwrap_or_default();
        let current_soul_rev = sha256_hex(&current_soul_bytes);
        if let Some(exp) = &req.expected_soul_revision {
            if exp != &current_soul_rev {
                return map_fs_error(SpaceFsError::RevisionConflict {
                    current_revision: current_soul_rev,
                    current_text: Some(String::from_utf8_lossy(&current_soul_bytes).to_string()),
                });
            }
        }
        if let Err(e) = atomic_write(&soul_path, new_soul.as_bytes()) {
            return map_fs_error(SpaceFsError::Io(e));
        }
    }

    let mut ay: AgentYaml = match serde_yaml::from_slice(&yaml_bytes) {
        Ok(a) => a,
        Err(e) => return map_fs_error(SpaceFsError::InvalidConfig(e.to_string())),
    };
    let previous_harness = crate::runtime::acp::normalize_harness(&ay.harness);
    let space_ids = req.space_ids.clone();
    apply_agent_yaml_patch(&mut ay, req);
    infer_harness_from_account(&state, &mut ay);
    if crate::runtime::acp::normalize_harness(&ay.harness) != previous_harness {
        let _ = state
            .storage
            .clear_agent_native_sessions(&space_id, &agent_id);
    }

    let persisted = persist_updated_agent(&root, &space_id, &agent_id, &yaml_path, &ay);
    if persisted.status() != StatusCode::OK {
        return persisted;
    }
    // A shared profile writes to other spaces and takes their locks.
    drop(guard);
    if let Err(resp) = apply_profile_updates(&state, &space_id, &agent_id, space_ids.as_deref()) {
        return resp;
    }
    agent_detail_response(&state, &root, &space_id, &agent_id)
}

fn apply_profile_updates(
    state: &AppState,
    space_id: &str,
    agent_id: &str,
    space_ids: Option<&[String]>,
) -> Result<(), Response> {
    if let Some(ids) = space_ids {
        crate::spaces::profiles::apply_space_access(&state.storage, space_id, agent_id, ids)
            .map_err(map_profile_error)?;
    }
    crate::spaces::profiles::propagate_identity(&state.storage, space_id, agent_id)
        .map_err(map_profile_error)
}

fn map_profile_error(err: crate::spaces::profiles::ProfileError) -> Response {
    use crate::spaces::profiles::ProfileError;
    match err {
        ProfileError::MainProtected(msg) => error_response(
            StatusCode::CONFLICT,
            ApiErrorEnvelope::new("main_agent_protected", msg, RetryPolicy::AfterChange),
        ),
        ProfileError::Diverged(msg) => error_response(
            StatusCode::CONFLICT,
            ApiErrorEnvelope::new("profile_diverged", msg, RetryPolicy::AfterChange),
        ),
        ProfileError::Invalid(msg) => error_response(
            StatusCode::BAD_REQUEST,
            ApiErrorEnvelope::new("invalid_membership", msg, RetryPolicy::AfterChange),
        ),
    }
}

fn agent_detail_response(
    state: &AppState,
    root: &std::path::Path,
    space_id: &str,
    agent_id: &str,
) -> Response {
    match load_and_validate_space(root, space_id) {
        Ok(loaded) => {
            let mut agents = loaded.agents;
            crate::spaces::profiles::attach_profile_ids(&state.storage, space_id, &mut agents);
            match agents.into_iter().find(|a| a.id == agent_id) {
                Some(detail) => (StatusCode::OK, Json(detail)).into_response(),
                None => error_response(
                    StatusCode::NOT_FOUND,
                    ApiErrorEnvelope::new("agent_not_found", "Agent not found", RetryPolicy::Never),
                ),
            }
        }
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("internal_error", e.to_string(), RetryPolicy::Safe),
        ),
    }
}

fn persist_updated_agent(
    root: &std::path::Path,
    space_id: &str,
    agent_id: &str,
    yaml_path: &std::path::Path,
    ay: &AgentYaml,
) -> Response {
    let out_yaml = match serde_yaml::to_string(ay) {
        Ok(s) => s,
        Err(e) => return map_fs_error(SpaceFsError::InvalidConfig(e.to_string())),
    };
    if let Err(e) = atomic_write(yaml_path, out_yaml.as_bytes()) {
        return map_fs_error(SpaceFsError::Io(e));
    }

    let agent_rel = format!("agents/{agent_id}");
    let _ = checkpoint_space(
        root,
        "user",
        &format!("Update agent {}", ay.name),
        Some(&[agent_rel.as_str()]),
    );

    match load_and_validate_space(root, space_id) {
        Ok(_) => (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response(),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorEnvelope::new("internal_error", e.to_string(), RetryPolicy::Safe),
        ),
    }
}

pub async fn delete_agent_handler(
    State(state): State<AppState>,
    AxumPath((space_id, agent_id)): AxumPath<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, true).await {
        return resp;
    }
    let root = match load_space_root(&state, &space_id) {
        Ok(r) => r,
        Err(resp) => return resp,
    };

    let _guard = lock_agent_files(&root);
    if let Err(err) = delete_agent_dir(&root, &agent_id) {
        return map_fs_error(err);
    }
    crate::spaces::profiles::unlink_deleted_agent(&state.storage, &space_id, &agent_id);

    let agent_rel = format!("agents/{agent_id}");
    let _ = checkpoint_space(
        &root,
        "user",
        &format!("Remove agent {agent_id}"),
        Some(&[agent_rel.as_str()]),
    );
    (
        StatusCode::OK,
        Json(serde_json::json!({ "v": API_VERSION, "deleted": agent_id })),
    )
        .into_response()
}
