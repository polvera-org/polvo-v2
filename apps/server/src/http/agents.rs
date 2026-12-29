use axum::Json;
use axum::extract::{Path as AxumPath, State};
use serde_json::{Value, json};

use crate::http::helpers::{Space, blocking};
use crate::http::{ApiError, ApiResult, AppState};
use crate::spaces::agent_ids::{SaveAgentError, free_name_in_space, save_agent};
use crate::spaces::create_agent::record_main_delegation;
use crate::spaces::fs::SpaceFsError;
use crate::spaces::git::checkpoint_space;
use crate::spaces::lock::lock_agent_files;
use crate::spaces::profiles::{
    SpaceFailures, apply_space_access, attach_profile_ids, propagate_identity, unlink_deleted_agent,
};
use crate::spaces::schema::{
    AgentYaml, load_and_validate_space, normalize_harness, remove_agent_folder, remove_agent_yaml,
    sha256_hex, stage_and_publish_agent,
};
use crate::storage::{AgentBusy, AgentInUse};
use crate::types::{
    API_VERSION, AgentDetail, AgentId, CreateAgentRequest, EventEnvelope, SpaceId,
    UpdateAgentRequest,
};

pub async fn create_agent_handler(
    State(state): State<AppState>,
    space: Space,
    Json(mut req): Json<CreateAgentRequest>,
) -> ApiResult<AgentDetail> {
    blocking(move || {
        let _guard = lock_agent_files(&space.root);
        let failed = |e: anyhow::Error| ApiError::fixable("create_agent_failed", e);
        if req.id.is_none() {
            let name = req.name.trim();
            let (id, name) = free_name_in_space(&state.storage, &space.root, &space.id, name, None)
                .map_err(failed)?;
            (req.id, req.name) = (Some(id), name);
        }
        let agent = stage_and_publish_agent(&space.root, &space.id, &req).map_err(failed)?;

        let _ = state
            .storage
            .sync_space_agents(&space.id, &[(agent.id.clone(), agent.name.clone())]);
        let main_id = load_and_validate_space(&space.root, &space.id)
            .map(|loaded| loaded.space_yaml.main_agent)
            .unwrap_or_else(|_| "polvo".into());
        let _ = record_main_delegation(&space.root, &main_id, &agent.id);
        let agent_rel = format!("agents/{}", agent.id);
        let main_yaml = format!("agents/{main_id}/agent.yaml");
        let _ = checkpoint_space(
            &space.root,
            "user",
            &format!("Add agent {}", agent.name),
            Some(&[agent_rel.as_str(), main_yaml.as_str()]),
        );

        let saved = load_and_validate_space(&space.root, &space.id)
            .ok()
            .and_then(|loaded| loaded.agents.into_iter().find(|a| a.id == agent.id));
        Ok(saved.unwrap_or(agent))
    })
    .await
    .map(Json)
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
        && let Ok(Some(account)) = state.storage.get_provider_account_secret(Some(alias))
    {
        ay.harness = harness_for_provider(&account.provider);
    }
    for fallback in &mut ay.fallbacks {
        if let Some(alias) = fallback.account_alias.as_deref()
            && let Ok(Some(account)) = state.storage.get_provider_account_secret(Some(alias))
        {
            fallback.harness = harness_for_provider(&account.provider);
        }
    }
}

fn apply_agent_yaml_patch(ay: &mut AgentYaml, req: UpdateAgentRequest) {
    if let Some(v) = req.name
        && !v.trim().is_empty()
    {
        ay.name = v.trim().to_string();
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
        ay.harness = normalize_harness(&v);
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
    space: Space,
    AxumPath((_, agent_id)): AxumPath<(SpaceId, AgentId)>,
    Json(req): Json<UpdateAgentRequest>,
) -> ApiResult<AgentDetail> {
    blocking(move || {
        let guard = lock_agent_files(&space.root);
        let agent_dir = space.root.join("agents").join(agent_id.as_str());
        let yaml_path = agent_dir.join("agent.yaml");
        if !yaml_path.is_file() {
            return Err(ApiError::not_found(
                "agent_not_found",
                "Agent not found in space",
            ));
        }

        let yaml_bytes = std::fs::read(&yaml_path)?;
        check_revision(req.expected_yaml_revision.as_deref(), &yaml_bytes)?;
        if req.soul.is_some() {
            let current_soul = std::fs::read(agent_dir.join("SOUL.md")).unwrap_or_default();
            check_revision(req.expected_soul_revision.as_deref(), &current_soul)?;
        }

        let before: AgentYaml = serde_yaml::from_slice(&yaml_bytes)
            .map_err(|e| SpaceFsError::InvalidConfig(e.to_string()))?;
        let mut ay = before.clone();
        let soul = req.soul.clone();
        let space_ids = req.space_ids.clone();
        apply_agent_yaml_patch(&mut ay, req);
        infer_harness_from_account(&state, &mut ay);
        let is_other_harness = normalize_harness(&ay.harness) != normalize_harness(&before.harness);
        let agent_id = save_agent(
            &state.storage,
            &space.root,
            &space.id,
            &agent_id,
            &before,
            ay,
            soul.as_deref(),
        )
        .map_err(|e| not_saved(e, &before.name))?;
        if is_other_harness {
            let _ = state
                .storage
                .clear_agent_native_sessions(&space.id, &agent_id);
        }
        load_and_validate_space(&space.root, &space.id).map_err(ApiError::internal)?;
        // A shared profile writes to other spaces and takes their locks.
        drop(guard);
        state
            .storage
            .event_streams
            .publish(EventEnvelope::change(&space.id, "agents.changed"));
        // An event may have waited for a workflow that now names the new id.
        state.turns.events_due.notify_one();

        let mut failed = SpaceFailures::default();
        let access = space_ids.map_or(Ok(()), |ids| {
            apply_space_access(&state.storage, &space.id, &agent_id, &ids, &mut failed)
        });
        // Also after a refusal: the spaces that keep the agent get what else was saved.
        let shared = propagate_identity(&state.storage, &space.id, &agent_id, &mut failed);
        access.and(shared)?;
        failed.into_result()?;
        agent_detail(&state, &space, &agent_id)
    })
    .await
    .map(Json)
}

fn not_saved(err: SaveAgentError, name: &str) -> ApiError {
    match err {
        SaveAgentError::Busy(AgentBusy::Working) => ApiError::conflict(
            "agent_busy",
            format!("{name} is working. Rename it when it is done."),
        ),
        SaveAgentError::Busy(AgentBusy::ProposalPending) => ApiError::conflict(
            "agent_busy",
            format!("{name} has a change that waits for your answer. Answer it, then rename."),
        ),
        SaveAgentError::Invalid(msg) => ApiError::fixable("invalid_config", msg),
        SaveAgentError::Failed(err) => ApiError::internal(format!("{err:#}")),
    }
}

fn in_use(why: AgentInUse) -> ApiError {
    match why {
        AgentInUse::Workflow(chat) => ApiError::conflict(
            "workflow_run_active",
            "A workflow that is still running needs this agent. Stop it first.",
        )
        .in_chat(chat),
        AgentInUse::Turn(chat) => ApiError::conflict(
            "agent_busy",
            "This agent is working. Delete it when it is done.",
        )
        .in_chat(chat),
    }
}

fn check_revision(expected: Option<&str>, current: &[u8]) -> Result<(), SpaceFsError> {
    let current_revision = sha256_hex(current);
    match expected {
        Some(expected) if expected != current_revision => Err(SpaceFsError::RevisionConflict {
            current_revision,
            current_text: Some(String::from_utf8_lossy(current).to_string()),
        }),
        _ => Ok(()),
    }
}

fn agent_detail(
    state: &AppState,
    space: &Space,
    agent_id: &AgentId,
) -> Result<AgentDetail, ApiError> {
    let mut agents = load_and_validate_space(&space.root, &space.id)
        .map_err(ApiError::internal)?
        .agents;
    attach_profile_ids(&state.storage, &space.id, &mut agents);
    agents
        .into_iter()
        .find(|a| a.id == *agent_id)
        .ok_or_else(|| ApiError::not_found("agent_not_found", "Agent not found"))
}

pub async fn delete_agent_handler(
    State(state): State<AppState>,
    space: Space,
    AxumPath((_, agent_id)): AxumPath<(SpaceId, AgentId)>,
) -> ApiResult<Value> {
    blocking(move || {
        let _guard = lock_agent_files(&space.root);
        let changed = state
            .storage
            .unless_in_use(&space.id, &agent_id, || {
                remove_agent_yaml(&space.root, &agent_id)
            })
            .map_err(ApiError::internal)?
            .map_err(in_use)??;
        // After the database is free again: the folder can be large.
        remove_agent_folder(&space.root, &agent_id);
        unlink_deleted_agent(&state.storage, &space.id, &agent_id);
        let _ = checkpoint_space(
            &space.root,
            "user",
            &format!("Remove agent {agent_id}"),
            Some(&changed.iter().map(String::as_str).collect::<Vec<_>>()),
        );
        Ok(json!({ "v": API_VERSION, "deleted": agent_id }))
    })
    .await
    .map(Json)
}
