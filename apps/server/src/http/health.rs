use std::path::Path;

use axum::Json;
use axum::extract::State;

use crate::http::helpers::blocking;
use crate::http::{ApiResult, AppState};
use crate::sandbox::{Backend, SANDBOX_TEMPLATE, SandcrabInstall};
use crate::types::{API_VERSION, HealthPrerequisites, HealthResponse, PrereqStatus, Prerequisite};

pub(super) async fn health_handler(State(state): State<AppState>) -> ApiResult<HealthResponse> {
    let data_dir = if state.data_dir_writable {
        Prerequisite {
            status: PrereqStatus::Ok,
            hint: "Data directory is writable".to_string(),
        }
    } else {
        Prerequisite {
            status: PrereqStatus::Error,
            hint: "Data directory is not writable".to_string(),
        }
    };

    let has_db_provider = state
        .storage
        .list_provider_accounts()
        .map(|a| !a.is_empty())
        .unwrap_or(false);
    let runtime_mode = state.runtime_mode.clone();
    let folder = state.data_dir.clone();
    let (sandbox, template, crabd, provider_key) = blocking(move || {
        Ok(probe_runtime_prerequisites(
            &runtime_mode,
            has_db_provider,
            &folder,
        ))
    })
    .await?;

    Ok(Json(HealthResponse {
        v: API_VERSION,
        version: env!("CARGO_PKG_VERSION").to_string(),
        runtime_mode: state.runtime_mode.clone(),
        prerequisites: HealthPrerequisites {
            sandbox,
            template,
            crabd,
            provider_key,
            data_dir,
        },
    }))
}

fn probe_runtime_prerequisites(
    runtime_mode: &str,
    has_db_provider: bool,
    data_dir: &Path,
) -> (Prerequisite, Prerequisite, Prerequisite, Prerequisite) {
    let has_env_key = [
        "SUBQ_API_KEY",
        "ANTHROPIC_API_KEY",
        "OPENAI_API_KEY",
        "OPENROUTER_API_KEY",
    ]
    .iter()
    .any(|k| std::env::var(k).ok().is_some_and(|v| !v.trim().is_empty()));

    let provider_key = if has_db_provider {
        Prerequisite {
            status: PrereqStatus::Ok,
            hint: "A provider account is configured in Settings -> Credentials".to_string(),
        }
    } else if has_env_key {
        Prerequisite {
            status: PrereqStatus::Ok,
            hint: "A provider API key is configured in the environment".to_string(),
        }
    } else if runtime_mode == "scripted" {
        Prerequisite {
            status: PrereqStatus::Missing,
            hint: "Not required for scripted runtime; set a provider key for live runs".to_string(),
        }
    } else {
        Prerequisite {
            status: PrereqStatus::Missing,
            hint: "Add a provider account in Settings -> Credentials or set SUBQ_API_KEY"
                .to_string(),
        }
    };

    let sandbox_error = match Backend::from_env() {
        Ok(Backend::Docker) => (!command_succeeds("docker", &["info"]))
            .then(|| "Docker daemon not reachable; required for sandboxes".to_string()),
        Ok(Backend::Libkrun) => SandcrabInstall::detect()
            .open(data_dir, Vec::new())
            .err()
            .map(|err| format!("{err:#}")),
        Err(err) => Some(err.to_string()),
    };
    let sandbox = match sandbox_error {
        None => Prerequisite {
            status: PrereqStatus::Ok,
            hint: "Sandboxes can start".to_string(),
        },
        Some(hint) => Prerequisite {
            status: PrereqStatus::Missing,
            hint,
        },
    };

    // Libkrun makes its disk from this image too.
    let image = format!("sandcrab/{SANDBOX_TEMPLATE}:0.1.0");
    let template_ok = command_succeeds("docker", &["image", "inspect", &image]);
    let template = if template_ok {
        Prerequisite {
            status: PrereqStatus::Ok,
            hint: format!(
                "Template image sandcrab/{}:0.1.0 is available",
                SANDBOX_TEMPLATE
            ),
        }
    } else {
        Prerequisite {
            status: PrereqStatus::Missing,
            hint: format!(
                "Template image sandcrab/{}:0.1.0 not found locally",
                SANDBOX_TEMPLATE
            ),
        }
    };

    let crabd = match SandcrabInstall::detect().crabd_path {
        Some(_) => Prerequisite {
            status: PrereqStatus::Ok,
            hint: "crabd binary is installed and readable".to_string(),
        },
        None => Prerequisite {
            status: PrereqStatus::Missing,
            hint: "crabd not found; set SANDCRAB_CRABD or install ~/.sandcrab/dist/current/crabd"
                .to_string(),
        },
    };

    (sandbox, template, crabd, provider_key)
}

fn command_succeeds(program: &str, args: &[&str]) -> bool {
    std::process::Command::new(program)
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}
