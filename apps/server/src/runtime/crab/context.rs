use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::Result;
use sandcrab_sdk::MountMode;
use serde_json::Value;
use tracing::warn;

use crate::proposals::{WorkingCopy, stage_working_copy, unsaved_files_prompt};
use crate::runtime::TurnRequest;
use crate::runtime::crab::environment::GUEST_HOME;
use crate::runtime::crab::prompt::{
    DEFAULT_SYSTEM_PROMPT, append_computer, append_missing, append_own_files, append_team,
    append_wiki_launch_map, compose_space_system_prompt,
};
use crate::runtime::crab::{CrabRuntimeServices, TurnEnvironment};
use crate::runtime::tools::tool_definitions;
use crate::spaces::snapshot::build_launch_snapshot;
use crate::types::{RunError, ServiceCredentialSecret};

pub struct PreparedSpaceTurn {
    pub system_prompt: String,
    pub env: TurnEnvironment,
    pub space_root: Option<PathBuf>,
    pub chosen_model: String,
    pub chosen_alias: Option<String>,
    pub tools: Vec<Value>,
    pub working_copy: Option<WorkingCopy>,
}

pub async fn prepare_space_turn(
    svc: Option<&CrabRuntimeServices>,
    req: &TurnRequest,
    data_dir: &Path,
    default_model: &str,
) -> Result<PreparedSpaceTurn, RunError> {
    let mut out = prepare_space(svc, req, data_dir, default_model)
        .await
        .map_err(|err| RunError {
            code: "invalid_space".to_string(),
            message: format!("{err:#}"),
        })?;
    append_computer(&mut out.system_prompt, &out.env);
    Ok(out)
}

async fn prepare_space(
    svc: Option<&CrabRuntimeServices>,
    req: &TurnRequest,
    data_dir: &Path,
    default_model: &str,
) -> Result<PreparedSpaceTurn> {
    let mut out = PreparedSpaceTurn {
        system_prompt: DEFAULT_SYSTEM_PROMPT.to_string(),
        env: TurnEnvironment::new(data_dir, &req.space_id),
        space_root: None,
        chosen_model: default_model.to_string(),
        chosen_alias: None,
        tools: Vec::new(),
        working_copy: None,
    };

    let Some(svc) = svc else {
        add_fallback_mounts(&mut out.env, req);
        return Ok(out);
    };
    let Ok(Some(space_rec)) = svc.storage.get_space(&req.space_id) else {
        add_fallback_mounts(&mut out.env, req);
        return Ok(out);
    };
    if space_rec.root_path.is_empty() {
        add_fallback_mounts(&mut out.env, req);
        return Ok(out);
    }

    let root = PathBuf::from(&space_rec.root_path);
    let bindings = svc.storage.project_folders(&req.space_id);

    let all_creds = svc
        .storage
        .list_service_credential_secrets(&req.space_id)
        .unwrap_or_default();
    let bound_aliases: HashSet<String> = all_creds.iter().map(|c| c.alias.clone()).collect();

    let snap = build_launch_snapshot(
        &root,
        &req.space_id,
        &req.agent_id,
        &bindings,
        &bound_aliases,
    )?;

    out.space_root = Some(root.clone());
    out.env.network = snap.network;
    out.tools = tool_definitions(snap.is_main_agent);
    if !snap.agent.model.trim().is_empty() {
        out.chosen_model = snap.agent.model.clone();
    }
    if let Some(alias) = snap.agent.account_alias.as_deref()
        && !alias.trim().is_empty()
    {
        out.chosen_alias = Some(alias.to_string());
    }
    apply_turn_overrides(&mut out, req);

    let memory_text = std::fs::read_to_string(&snap.memory_md).unwrap_or_default();
    let memory_index = crate::proposals::compact_memory_for_launch(&memory_text, &snap.memory_dir);
    out.system_prompt =
        compose_space_system_prompt(&snap.agent.soul, &memory_index, snap.is_main_agent);
    if snap.is_main_agent {
        append_team(&mut out.system_prompt, &snap.team);
    }
    append_wiki_launch_map(&mut out.system_prompt, &snap.wiki_dir);
    if let Ok(Some(notices)) =
        crate::proposals::take_undelivered_notice_prompt(&svc.storage, &req.space_id, &req.agent_id)
    {
        out.system_prompt.push_str("\n\n");
        out.system_prompt.push_str(&notices);
    }
    append_missing(&mut out.system_prompt, &snap.missing_bindings);
    mount_snapshot_dirs(&mut out, &snap);
    stage_self_working_copy(&mut out, svc, req, &root).await;

    add_accounts(
        &mut out.env,
        svc,
        req,
        &snap.agent.credential_aliases,
        all_creds,
    );
    Ok(out)
}

fn apply_turn_overrides(out: &mut PreparedSpaceTurn, req: &TurnRequest) {
    if let Some(model) = req
        .model_override
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        out.chosen_model = model.to_string();
    }
    if req.model_override.is_some() || req.harness_override.is_some() {
        out.chosen_alias = req
            .account_override
            .as_deref()
            .map(str::trim)
            .filter(|alias| !alias.is_empty())
            .map(ToString::to_string);
        return;
    }
    if let Some(alias) = req
        .account_override
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        out.chosen_alias = Some(alias.to_string());
    }
}

fn mount_snapshot_dirs(
    out: &mut PreparedSpaceTurn,
    snap: &crate::spaces::snapshot::LaunchSnapshot,
) {
    for proj in &snap.projects {
        if proj.host_path.is_dir() {
            let guest_path = format!("/workspace/projects/{}", proj.alias);
            if out.env.default_cwd == GUEST_HOME {
                out.env.default_cwd = guest_path.clone();
            }
            out.env
                .mount(&proj.host_path, guest_path, MountMode::ReadWrite);
        }
    }
    if snap.wiki_dir.is_dir() {
        out.env
            .mount(&snap.wiki_dir, "/workspace/wiki", MountMode::ReadWrite);
        if out.env.default_cwd == GUEST_HOME {
            out.env.default_cwd = "/workspace/wiki".to_string();
        }
    }
}

async fn stage_self_working_copy(
    out: &mut PreparedSpaceTurn,
    svc: &CrabRuntimeServices,
    req: &TurnRequest,
    root: &std::path::Path,
) {
    let (workcopies_dir, root, turn) =
        (svc.workcopies_dir.clone(), root.to_path_buf(), req.clone());
    // It waits for the agent files' lock, which a commit may hold.
    let staged = tokio::task::spawn_blocking(move || {
        stage_working_copy(
            &workcopies_dir,
            &root,
            &turn.space_id,
            &turn.agent_id,
            &turn.thread_id,
            &turn.run_id,
        )
    })
    .await;
    match staged.map_err(anyhow::Error::from).flatten() {
        Ok(copy) => {
            out.env
                .mount(copy.self_dir(), "/workspace/self", MountMode::ReadWrite);
            let unsaved = unsaved_files_prompt(&svc.storage, &copy).unwrap_or_else(|err| {
                warn!(run_id = %req.run_id, error = %err, "the agent is not told about unsaved files");
                None
            });
            append_own_files(&mut out.system_prompt, unsaved.as_deref());
            out.working_copy = Some(copy);
        }
        Err(err) => {
            warn!(run_id = %req.run_id, error = %err, "the agent runs without its own files");
        }
    }
}

fn add_fallback_mounts(env: &mut TurnEnvironment, req: &TurnRequest) {
    env.default_cwd = "/workspace/project".to_string();
    env.mount(&req.project_dir, "/workspace/project", MountMode::ReadWrite);
    env.mount(&req.readonly_dir, "/workspace/fixture", MountMode::ReadOnly);
}

fn add_accounts(
    env: &mut TurnEnvironment,
    svc: &CrabRuntimeServices,
    req: &TurnRequest,
    assigned_aliases: &[String],
    credentials: Vec<ServiceCredentialSecret>,
) {
    match svc.storage.get_space_git_auth_secret(&req.space_id) {
        Ok(Some(auth)) => match svc.secrets.decrypt(&auth.encrypted_token) {
            Ok(token) => env.sign_in_to_git(&auth.provider_host, &auth.username, token),
            Err(err) => {
                warn!(run_id = %req.run_id, error = %err, "the turn runs without its Git sign-in")
            }
        },
        Ok(None) => {}
        Err(err) => {
            warn!(run_id = %req.run_id, error = %err, "the turn runs without its Git sign-in")
        }
    }
    for credential in credentials {
        if !assigned_aliases.contains(&credential.alias) {
            continue;
        }
        match svc.secrets.decrypt(&credential.encrypted_secret) {
            Ok(secret) => env.add_credential(&credential, secret),
            Err(err) => {
                warn!(run_id = %req.run_id, alias = %credential.alias, error = %err, "the turn runs without a service credential")
            }
        }
    }
}
