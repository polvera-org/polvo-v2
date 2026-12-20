use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use sandcrab_sdk::MountMode;
use serde_json::Value;
use tracing::warn;

use crate::broker::build_git_credential_helper_script;
use crate::proposals::{WorkingCopy, stage_working_copy, unsaved_files_prompt};
use crate::runtime::TurnRequest;
use crate::runtime::crab::prompt::{
    DEFAULT_SYSTEM_PROMPT, append_own_files, append_team, append_wiki_launch_map,
    compose_space_system_prompt,
};
use crate::runtime::crab::{CrabRuntimeServices, sandbox};
use crate::runtime::tools::tool_definitions;
use crate::spaces::snapshot::build_launch_snapshot;
use crate::types::ServiceCredentialSecret;

pub struct PreparedSpaceTurn {
    pub system_prompt: String,
    pub default_cwd: String,
    pub mounts: Vec<sandbox::MountEntry>,
    pub space_root: Option<PathBuf>,
    pub chosen_model: String,
    pub chosen_alias: Option<String>,
    pub tools: Vec<Value>,
    pub git_helper_dir: Option<PathBuf>,
    pub working_copy: Option<WorkingCopy>,
}

pub async fn prepare_space_turn(
    svc: Option<&CrabRuntimeServices>,
    req: &TurnRequest,
    default_model: &str,
) -> PreparedSpaceTurn {
    let mut out = PreparedSpaceTurn {
        system_prompt: DEFAULT_SYSTEM_PROMPT.to_string(),
        default_cwd: "/workspace/project".to_string(),
        mounts: Vec::new(),
        space_root: None,
        chosen_model: default_model.to_string(),
        chosen_alias: None,
        tools: Vec::new(),
        git_helper_dir: None,
        working_copy: None,
    };

    let Some(svc) = svc else {
        add_fallback_mounts(&mut out.mounts, req);
        return out;
    };
    let Ok(Some(space_rec)) = svc.storage.get_space(&req.space_id) else {
        add_fallback_mounts(&mut out.mounts, req);
        return out;
    };
    if space_rec.root_path.is_empty() {
        add_fallback_mounts(&mut out.mounts, req);
        return out;
    }

    let root = PathBuf::from(&space_rec.root_path);
    let bindings = svc.storage.project_folders(&req.space_id);

    let all_creds = svc
        .storage
        .list_service_credential_secrets(&req.space_id)
        .unwrap_or_default();
    let bound_aliases: HashSet<String> = all_creds.iter().map(|c| c.alias.clone()).collect();

    let Ok(snap) = build_launch_snapshot(
        &root,
        &req.space_id,
        &req.agent_id,
        &bindings,
        &bound_aliases,
    ) else {
        add_fallback_mounts(&mut out.mounts, req);
        return out;
    };

    out.space_root = Some(root.clone());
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
    mount_snapshot_dirs(&mut out, &snap);
    stage_self_working_copy(&mut out, svc, req, &root).await;

    mint_assigned_broker_handles(
        svc,
        req,
        &snap.agent.credential_aliases,
        all_creds,
        &mut out.system_prompt,
    )
    .await;
    out.git_helper_dir = stage_space_git_helper(svc, req).await;

    if out.mounts.is_empty() {
        add_fallback_mounts(&mut out.mounts, req);
    }
    out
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
            out.mounts.push(sandbox::MountEntry {
                host_path: proj.host_path.clone(),
                guest_path: PathBuf::from(format!("/workspace/projects/{}", proj.alias)),
                mode: MountMode::ReadWrite,
            });
            if out.default_cwd == "/workspace/project" {
                out.default_cwd = format!("/workspace/projects/{}", proj.alias);
            }
        }
    }
    if snap.wiki_dir.is_dir() {
        out.mounts.push(sandbox::MountEntry {
            host_path: snap.wiki_dir.clone(),
            guest_path: PathBuf::from("/workspace/wiki"),
            mode: MountMode::ReadWrite,
        });
        if out.default_cwd == "/workspace/project" {
            out.default_cwd = "/workspace/wiki".to_string();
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
            out.mounts.push(sandbox::MountEntry {
                host_path: copy.self_dir(),
                guest_path: PathBuf::from("/workspace/self"),
                mode: MountMode::ReadWrite,
            });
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

fn add_fallback_mounts(mounts: &mut Vec<sandbox::MountEntry>, req: &TurnRequest) {
    mounts.push(sandbox::MountEntry {
        host_path: PathBuf::from(&req.project_dir),
        guest_path: PathBuf::from("/workspace/project"),
        mode: MountMode::ReadWrite,
    });
    mounts.push(sandbox::MountEntry {
        host_path: PathBuf::from(&req.readonly_dir),
        guest_path: PathBuf::from("/workspace/fixture"),
        mode: MountMode::ReadOnly,
    });
}

async fn mint_assigned_broker_handles(
    svc: &CrabRuntimeServices,
    req: &TurnRequest,
    assigned_aliases: &[String],
    all_creds: Vec<ServiceCredentialSecret>,
    system_prompt: &mut String,
) {
    let Some(broker) = &svc.broker else { return };
    if assigned_aliases.is_empty() {
        return;
    }
    let mut lines = Vec::new();
    for cred in all_creds {
        let ServiceCredentialSecret {
            alias,
            upstream_origin: origin,
            scheme,
            header_name,
            encrypted_secret,
        } = cred;
        if assigned_aliases.contains(&alias)
            && let Ok(secret) = svc.secrets.decrypt(&encrypted_secret)
            && let Ok(handle) = broker
                .mint_handle(
                    &req.space_id,
                    &req.agent_id,
                    &req.run_id,
                    &alias,
                    &origin,
                    &scheme,
                    &header_name,
                    secret,
                    Duration::from_secs(3600),
                )
                .await
        {
            lines.push(format!(
                "- `{alias}` ({origin}): http://host.docker.internal:{}/{handle}",
                broker.port()
            ));
        }
    }
    if !lines.is_empty() {
        system_prompt.push_str(
            "\n\nAssigned service credential broker endpoints (never expect raw keys in env):\n",
        );
        system_prompt.push_str(&lines.join("\n"));
    }
}

async fn stage_space_git_helper(svc: &CrabRuntimeServices, req: &TurnRequest) -> Option<PathBuf> {
    let broker = svc.broker.as_ref()?;
    let auth = svc
        .storage
        .get_space_git_auth_secret(&req.space_id)
        .ok()??;
    let tok = svc.secrets.decrypt(&auth.encrypted_token).ok()?;
    let origin = format!("https://{}", auth.provider_host);
    let handle = broker
        .mint_handle(
            &req.space_id,
            &req.agent_id,
            &req.run_id,
            "__space_git__",
            &origin,
            "basic",
            "Authorization",
            format!("{}:{tok}", auth.username),
            Duration::from_secs(3600),
        )
        .await
        .ok()?;
    let helper_dir = std::env::temp_dir().join(format!("polvo-git-{}", req.run_id));
    std::fs::create_dir_all(&helper_dir).ok()?;
    let script = build_git_credential_helper_script(&auth.provider_host, broker.port(), &handle);
    let script_path = helper_dir.join("git-credential-polvo");
    std::fs::write(&script_path, script).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&script_path, std::fs::Permissions::from_mode(0o700));
    }
    Some(helper_dir)
}
