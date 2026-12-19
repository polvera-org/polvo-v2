use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};

use crate::http::{AppState, authenticate};
use crate::types::{API_VERSION, HealthPrerequisites, HealthResponse, PrereqStatus, Prerequisite};

pub(crate) async fn health_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(resp) = authenticate(&state, &headers, &uri, false).await {
        return resp;
    }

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
    let (docker, template, crabd, provider_key) =
        probe_runtime_prerequisites(&state.runtime_mode, has_db_provider);

    let resp = HealthResponse {
        v: API_VERSION,
        version: env!("CARGO_PKG_VERSION").to_string(),
        runtime_mode: state.runtime_mode.clone(),
        prerequisites: HealthPrerequisites {
            docker,
            template,
            crabd,
            provider_key,
            data_dir,
        },
    };
    (StatusCode::OK, Json(resp)).into_response()
}

fn probe_runtime_prerequisites(
    runtime_mode: &str,
    has_db_provider: bool,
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

    let docker_ok = command_succeeds("docker", &["info"]);
    let docker = if docker_ok {
        Prerequisite {
            status: PrereqStatus::Ok,
            hint: "Docker daemon is reachable".to_string(),
        }
    } else {
        Prerequisite {
            status: PrereqStatus::Missing,
            hint: "Docker daemon not reachable; required for Docker sandbox backend".to_string(),
        }
    };

    let template_ok = docker_ok
        && command_succeeds(
            "docker",
            &[
                "image",
                "inspect",
                &format!("sandcrab/{}:0.1.0", crate::runtime::crab::DEFAULT_TEMPLATE),
            ],
        );
    let template = if template_ok {
        Prerequisite {
            status: PrereqStatus::Ok,
            hint: format!(
                "Template image sandcrab/{}:0.1.0 is available",
                crate::runtime::crab::DEFAULT_TEMPLATE
            ),
        }
    } else {
        Prerequisite {
            status: PrereqStatus::Missing,
            hint: format!(
                "Template image sandcrab/{}:0.1.0 not found locally",
                crate::runtime::crab::DEFAULT_TEMPLATE
            ),
        }
    };

    let crabd = match crate::runtime::crab::detect_crabd_path() {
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

    (docker, template, crabd, provider_key)
}

fn command_succeeds(program: &str, args: &[&str]) -> bool {
    std::process::Command::new(program)
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}
