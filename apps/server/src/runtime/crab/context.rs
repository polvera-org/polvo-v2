use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use sandcrab_sdk::MountMode;
use serde_json::Value;
use tracing::warn;

use crate::proposals::{
    WorkingCopy, stage_waiting_files, stage_working_copy, unsaved_files_prompt,
};
use crate::runtime::TurnRequest;
use crate::runtime::crab::environment::{
    GUEST_TASKS, GUEST_WAITING, GUEST_WORKFLOWS, check_project_folder,
};
use crate::runtime::crab::{CrabRuntimeServices, TurnEnvironment};
use crate::runtime::prompt::{
    WITHOUT_SPACE, append_arms, append_computer, append_home_is_read_only, append_missing,
    append_others, append_own_files, append_owner, append_projects, append_proposes_nothing,
    append_tasks, append_team, append_text, append_waiting, append_wiki_launch_map,
    compose_space_system_prompt, context_block,
};
use crate::runtime::tools::{is_outside_chat, tool_definitions};
use crate::runtime::workbench_tools::ssh_port;
use crate::sandbox::MountEntry;
use crate::spaces::owner::read_owner_profile;
use crate::spaces::snapshot::{LaunchSnapshot, ProjectMountSpec, build_launch_snapshot};
use crate::storage::Storage;
use crate::types::{RunError, ServiceCredentialSecret};

pub struct PreparedSpaceTurn {
    /// The same from turn to turn, unless what the agent is or a setting changed.
    pub system_prompt: String,
    /// The block with what changes between turns. Empty without a space.
    pub context: String,
    pub env: TurnEnvironment,
    pub space_root: Option<PathBuf>,
    pub chosen_model: String,
    pub chosen_alias: Option<String>,
    pub tools: Vec<Value>,
    pub working_copy: Option<WorkingCopy>,
    /// The notices of the owner's decisions in the block.
    pub decisions: Vec<String>,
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
    out.env.add_chat_folders(data_dir, &req.thread_id);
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
        system_prompt: WITHOUT_SPACE.to_string(),
        context: String::new(),
        env: TurnEnvironment::new(data_dir, &req.space_id),
        space_root: None,
        chosen_model: default_model.to_string(),
        chosen_alias: None,
        tools: Vec::new(),
        working_copy: None,
        decisions: Vec::new(),
    };

    let Some(svc) = svc else {
        add_fallback_mounts(&mut out.env, req);
        return Ok(out);
    };
    let outside = is_outside_chat(Some(&svc.storage), &req.space_id, Some(&req.thread_id));
    if outside {
        out.env.set_outside_chat(&req.thread_id);
    }
    let Ok(Some(space_rec)) = svc.storage.get_space(&req.space_id) else {
        add_fallback_mounts(&mut out.env, req);
        return Ok(out);
    };
    if space_rec.root_path.is_empty() {
        add_fallback_mounts(&mut out.env, req);
        return Ok(out);
    }

    let root = PathBuf::from(&space_rec.root_path);
    // A space from before Polvo refused it can be in a project. Its agents could then rewrite it.
    let canonical = root.canonicalize().unwrap_or(root.clone());
    if let Some(project) = svc.storage.projects_overlapping(&canonical)?.first() {
        bail!(
            "The space is inside the project {}, or holds it, so agents of that project could change it. Move the space out of the project, or detach the project.",
            project.display()
        );
    }
    let bindings = svc.storage.project_folders(&req.space_id);

    let all_creds = svc
        .storage
        .list_service_credential_secrets(&req.space_id)
        .unwrap_or_default();
    let bound_aliases: HashSet<String> = all_creds.iter().map(|c| c.alias.clone()).collect();

    let mut snap = build_launch_snapshot(
        &root,
        &req.space_id,
        &req.agent_id,
        &bindings,
        &bound_aliases,
    )?;

    out.space_root = Some(root.clone());
    out.env.sandbox.network = snap.network;
    out.tools = tool_definitions(&svc.storage, req, snap.is_main_agent);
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
    append_owner(&mut out.system_prompt, &read_owner_profile(data_dir));
    if snap.is_main_agent {
        append_team(&mut out.system_prompt, &snap.team);
    }
    append_wiki_launch_map(&mut out.system_prompt, &snap.wiki_dir);
    append_tasks(&mut out.system_prompt, &snap.agent.id);
    if outside {
        append_home_is_read_only(&mut out.context);
    }
    // The decisions can hold the owner's own words. They wait for a chat of the owner's.
    if !outside
        && let Ok(Some((decisions, ids))) =
            crate::proposals::undelivered_notice_prompt(&svc.storage, &req.space_id, &req.agent_id)
    {
        append_text(&mut out.context, &decisions);
        out.decisions = ids;
    }
    mount_snapshot_dirs(&mut out.env, &mut snap, data_dir, &svc.storage);
    let others = others_at_work(svc, req, &snap, &bindings, outside);
    append_projects(&mut out.system_prompt, &snap.projects);
    append_others(&mut out.context, &others);
    append_missing(&mut out.context, &snap.missing_bindings, outside);
    stage_self_working_copy(&mut out, svc, req, &root, outside).await;

    add_accounts(
        &mut out.env,
        svc,
        req,
        &snap.agent.credential_aliases,
        all_creds,
    );
    if !outside {
        match svc.arms.list() {
            Ok(arms) => {
                append_arms(&mut out.context, &arms);
                // A workbench has the network. A space that has it off must not get out through
                // one. A sandbox whose port fails does not start, so only a turn that can use the
                // port has it.
                if out.env.sandbox.network && !arms.is_empty() {
                    out.env.sandbox.answered_port = Some(ssh_port(svc, req));
                }
            }
            Err(err) => tracing::warn!(error = %format!("{err:#}"), "failed to list the arms"),
        }
    }
    out.context = context_block(&out.context);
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

/// Mounts the projects at their real paths, so that a Git worktree works in the sandbox and on the
/// host. A project that cannot be mounted becomes a missing one.
fn mount_snapshot_dirs(
    env: &mut TurnEnvironment,
    snap: &mut LaunchSnapshot,
    data_dir: &Path,
    storage: &Storage,
) {
    let missing = &mut snap.missing_bindings;
    snap.projects.retain(|project| {
        let folder = &project.host_path;
        let checked = check_project_folder(data_dir, folder).and_then(|()| {
            // Older versions attached a project inside another. An agent could swap its folder.
            let projects = storage.projects_overlapping(folder)?;
            match projects.iter().find(|other| *other != folder) {
                Some(other) => bail!(
                    "it is inside the project {}, or holds it. Detach one of them",
                    other.display()
                ),
                None => Ok(()),
            }
        });
        if let Err(err) = &checked {
            missing.push(format!("Project '{}': {err}.", project.alias));
        }
        checked.is_ok()
    });
    if let Some(project) = snap.projects.first() {
        env.sandbox.default_cwd = project.host_path.to_string_lossy().to_string();
    }
    for folder in snap.projects.iter().map(|p| &p.host_path) {
        // Two projects can have one folder.
        if env.sandbox.mounts.iter().any(|m| m.guest_path == *folder) {
            continue;
        }
        // Not `TurnEnvironment::mount`: if a link replaces the folder now, the sandbox must not start.
        env.sandbox.mounts.push(MountEntry {
            host_path: folder.clone(),
            guest_path: folder.clone(),
            mode: MountMode::ReadWrite,
        });
    }
    if snap.wiki_dir.is_dir() {
        env.sandbox
            .mount(&snap.wiki_dir, "/workspace/wiki", MountMode::ReadWrite);
    }
    env.sandbox
        .mount(&snap.tasks_dir, GUEST_TASKS, MountMode::ReadWrite);
    env.sandbox
        .mount(&snap.workflows_dir, GUEST_WORKFLOWS, MountMode::ReadWrite);
}

/// One line for each other active run whose agent has a folder of this agent's projects. A chat
/// from outside is not told what a run works on: that can be the owner's words.
fn others_at_work(
    svc: &CrabRuntimeServices,
    req: &TurnRequest,
    snap: &LaunchSnapshot,
    folders: &HashMap<String, PathBuf>,
    outside: bool,
) -> Vec<String> {
    let active = svc
        .storage
        .active_agents(&req.space_id)
        .unwrap_or_else(|err| {
            warn!(run_id = %req.run_id, error = %err, "the agent is not told who else is working");
            Vec::new()
        });
    let mut lines = Vec::new();
    for other in active.iter().filter(|other| other.run_id != req.run_id) {
        let Some(agent) = snap.team.iter().find(|agent| agent.id == other.agent_id) else {
            continue;
        };
        let theirs: Vec<_> = agent
            .projects
            .iter()
            .filter_map(|p| folders.get(p))
            .collect();
        let is_shared = |project: &&ProjectMountSpec| theirs.contains(&&project.host_path);
        let shared: Vec<_> = snap
            .projects
            .iter()
            .filter(is_shared)
            .map(|p| p.alias.as_str())
            .collect();
        if !shared.is_empty() {
            let mut line = format!("{} in {}", agent.id, shared.join(", "));
            if !outside {
                line = format!("{line}: {}", other.task);
            }
            lines.push(line);
        }
    }
    lines
}

async fn stage_self_working_copy(
    out: &mut PreparedSpaceTurn,
    svc: &CrabRuntimeServices,
    req: &TurnRequest,
    root: &std::path::Path,
    outside: bool,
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
                .sandbox
                .mount(copy.self_dir(), "/workspace/self", MountMode::ReadWrite);
            append_own_files(&mut out.system_prompt, &copy.agent_id, &copy.self_dir());
            if outside {
                append_proposes_nothing(&mut out.context);
                out.working_copy = Some(copy);
                return;
            }
            let unsaved = unsaved_files_prompt(&svc.storage, &copy).unwrap_or_else(|err| {
                warn!(run_id = %req.run_id, error = %err, "the agent is not told about unsaved files");
                None
            });
            append_text(&mut out.context, unsaved.as_deref().unwrap_or_default());
            match stage_waiting_files(&svc.storage, &copy) {
                Ok(waiting) if waiting.is_empty() => {}
                Ok(waiting) => {
                    out.env
                        .sandbox
                        .mount(copy.waiting_dir(), GUEST_WAITING, MountMode::ReadOnly);
                    append_waiting(&mut out.context, &waiting);
                }
                Err(err) => {
                    warn!(run_id = %req.run_id, error = %err, "the agent is not told what waits for the owner")
                }
            }
            out.working_copy = Some(copy);
        }
        Err(err) => {
            warn!(run_id = %req.run_id, error = %err, "the agent runs without its own files");
        }
    }
}

fn add_fallback_mounts(env: &mut TurnEnvironment, req: &TurnRequest) {
    env.sandbox.default_cwd = "/workspace/project".to_string();
    env.sandbox
        .mount(&req.project_dir, "/workspace/project", MountMode::ReadWrite);
    env.sandbox
        .mount(&req.readonly_dir, "/workspace/fixture", MountMode::ReadOnly);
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
