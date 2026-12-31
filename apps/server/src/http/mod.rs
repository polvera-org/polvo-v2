pub mod agents;
mod arms;
mod attachments;
mod context;
pub mod credentials;
pub mod delegations;
mod error;
mod extension_events;
mod extensions;
pub mod files;
mod folders;
mod health;
mod helpers;
pub mod oauth;
mod profile;
pub mod projects;
pub mod proposals;
mod schedules;
mod security;
mod space_git;
pub mod spaces;
mod static_assets;
mod tasks;
mod threads;
mod trace;
pub mod usage;
mod webhooks;
pub mod wiki;
pub mod wiki_rename;
pub mod workflows;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::routing::{any, delete, get, patch, post, put};

use crate::arms::{ConnectedArms, JoinCodes};
use crate::auth::AuthService;
use crate::oauth::OAuthSignIns;
use crate::runtime::Runtime;
use crate::runtime::crab::CrabRuntimeServices;
use crate::storage::{SecretStore, Storage};
use crate::turns::Turns;
use crate::wiki::WikiIndexManager;

pub use error::{ApiError, ApiResult};

#[derive(Clone)]
pub struct AppState {
    pub storage: Storage,
    pub auth: AuthService,
    pub turns: Turns,
    pub wiki_index: WikiIndexManager,
    pub secrets: SecretStore,
    pub oauth: OAuthSignIns,
    pub join_codes: JoinCodes,
    pub arms: ConnectedArms,
    pub data_dir: PathBuf,
    pub data_dir_writable: bool,
    pub runtime_mode: String,
    /// The workflow engine. It lives as long as the server.
    pub workflows: Arc<sandcrab_workflow::Engine>,
    pub stopping_workflows: workflows::StoppingRuns,
}

impl AppState {
    pub fn new(
        auth: AuthService,
        services: CrabRuntimeServices,
        runtime: Arc<dyn Runtime>,
        runtime_mode: &str,
    ) -> anyhow::Result<Self> {
        // No password, no sessions: an upgrade from pairing or a reset signs every browser out.
        if !auth.password_set()
            && let Err(err) = services.storage.end_auth_sessions(None)
        {
            tracing::error!(error = %err, "failed to end the sessions of a Polvo without a password");
        }
        let turns = Turns::new(
            services.storage.clone(),
            runtime,
            crate::workflows::TURN_HOOKS,
            services.data_dir.clone(),
        );
        let workflows = crate::workflows::open(&turns, &services.data_dir)?;
        Ok(Self {
            arms: services.arms,
            storage: services.storage,
            auth,
            turns,
            wiki_index: services.wiki_index,
            secrets: services.secrets,
            data_dir_writable: is_dir_writable(&services.data_dir),
            oauth: OAuthSignIns::new(services.data_dir.clone()),
            join_codes: JoinCodes::default(),
            data_dir: services.data_dir,
            runtime_mode: runtime_mode.to_string(),
            workflows,
            stopping_workflows: Default::default(),
        })
    }
}

fn is_dir_writable(dir: &Path) -> bool {
    let probe = dir.join(".polvo_write_probe");
    let written = std::fs::write(&probe, b"ok").is_ok();
    let _ = std::fs::remove_file(&probe);
    written
}

pub fn build_router(state: AppState) -> Router {
    let api_router = Router::new()
        .route("/api/v1/health", get(health::health_handler))
        .route("/api/v1/folders", get(folders::list_folders_handler))
        .route(
            "/api/v1/profile",
            get(profile::get_profile_handler).put(profile::save_profile_handler),
        )
        .route("/api/v1/arms", get(arms::list_arms_handler))
        .route("/api/v1/arms/codes", post(arms::make_code_handler))
        .route("/api/v1/arms/{arm_id}", delete(arms::remove_arm_handler))
        .route(
            "/api/v1/arms/{arm_id}/update",
            post(arms::update_arm_handler),
        )
        .route(
            "/api/v1/arms/{arm_id}/workbenches",
            get(arms::list_workbenches_handler),
        )
        .route(
            "/api/v1/arms/{arm_id}/workbenches/{space_id}/{name}/{id}",
            delete(arms::remove_workbench_handler),
        )
        .route("/api/v1/wiki-search", get(wiki::wiki_search_setup_handler))
        .route(
            "/api/v1/wiki-search/install",
            post(wiki::wiki_search_install_handler),
        )
        .route(
            "/api/v1/spaces",
            get(threads::list_spaces_handler).post(spaces::create_or_open_space_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}",
            get(spaces::get_space_detail_handler).patch(spaces::update_space_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/threads",
            post(spaces::create_thread_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/threads/{thread_id}",
            get(threads::get_thread_snapshot_handler).delete(threads::delete_thread_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/threads/{thread_id}/queue/send",
            post(threads::send_queue_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/threads/{thread_id}/queue/{queued_id}",
            delete(threads::remove_queued_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/threads/{thread_id}/attachments",
            post(attachments::attach_file_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/threads/{thread_id}/attachments/{name}",
            get(attachments::read_picture_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/threads/{thread_id}/tool-images/{name}",
            get(attachments::read_tool_image_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/agents",
            post(agents::create_agent_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/agents/{agent_id}",
            patch(agents::update_agent_handler).delete(agents::delete_agent_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/projects",
            post(projects::attach_project_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/projects/{project_id}",
            delete(projects::remove_project_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/history",
            get(spaces::space_history_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/projects/{project_id}/history",
            get(projects::project_history_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/files",
            get(files::list_files_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/agent-pictures/{*path}",
            get(files::read_agent_picture_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/file",
            get(files::read_file_handler)
                .put(files::save_file_handler)
                .post(files::create_file_handler)
                .delete(files::delete_file_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/tasks",
            get(tasks::list_tasks_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/tasks/{task_id}",
            delete(tasks::delete_task_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/tasks/{task_id}/comments",
            post(tasks::comment_on_task_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/tasks/{task_id}/files",
            post(tasks::add_task_file_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/tasks/{task_id}/pictures/{*path}",
            get(tasks::read_task_picture_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/wiki/search",
            get(wiki::wiki_search_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/wiki/links",
            get(wiki::wiki_links_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/wiki/graph",
            get(wiki::wiki_graph_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/wiki/reindex",
            post(wiki::wiki_reindex_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/wiki/rename-preview",
            get(wiki_rename::wiki_rename_preview_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/wiki/rename",
            post(wiki_rename::wiki_rename_apply_handler),
        )
        .route(
            "/api/v1/credentials/providers",
            get(credentials::list_provider_accounts_handler)
                .post(credentials::upsert_provider_account_handler),
        )
        .route(
            "/api/v1/credentials/providers/{id}",
            delete(credentials::delete_provider_account_handler)
                .patch(credentials::update_provider_account_handler),
        )
        .route(
            "/api/v1/credentials/providers/{id}/check",
            post(credentials::check_provider_account_handler),
        )
        .route(
            "/api/v1/credentials/providers/{id}/available-models",
            get(credentials::list_available_models_handler),
        )
        .route(
            "/api/v1/credentials/oauth/start",
            post(oauth::start_oauth_handler),
        )
        .route(
            "/api/v1/credentials/oauth/{id}",
            get(oauth::oauth_status_handler).delete(oauth::cancel_oauth_handler),
        )
        .route(
            "/api/v1/credentials/oauth/{id}/code",
            post(oauth::submit_oauth_code_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/credentials/services",
            get(credentials::list_service_credentials_handler)
                .post(credentials::upsert_service_credential_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/credentials/services/{id}",
            delete(credentials::delete_service_credential_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/extensions",
            get(extensions::list_extensions_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/extensions/{extension_id}",
            put(extensions::connect_extension_handler)
                .delete(extensions::disconnect_extension_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/extensions/{extension_id}/setup",
            put(extensions::set_up_extension_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/git-auth",
            get(credentials::get_space_git_auth_handler)
                .put(credentials::upsert_space_git_auth_handler)
                .delete(credentials::delete_space_git_auth_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/usage",
            get(usage::get_space_usage_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/activity",
            get(usage::get_activity_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/runs/{run_id}/dismiss",
            post(usage::dismiss_run_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/runs/{run_id}/trace",
            get(trace::get_trace_handler),
        )
        .merge(proposal_routes())
        .merge(extension_events::routes())
        .merge(schedules::routes())
        .route(
            "/api/v1/spaces/{space_id}/delegations",
            get(delegations::list_delegations_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/workflows/runs",
            get(workflows::list_workflow_runs_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/workflows/runs/{run_id}/cancel",
            post(workflows::stop_workflow_run_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/workflows/runs/{run_id}/steps/{step_id}/retry",
            post(workflows::retry_workflow_step_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/commands",
            post(threads::commands_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/events",
            get(threads::events_handler),
        )
        .route("/api/v1/auth/sign-out", post(security::sign_out_handler))
        .route(
            "/api/v1/auth/password",
            post(security::change_password_handler),
        )
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            security::require_login,
        ))
        // These are how a browser signs in, so they come after the login check.
        .route("/api/v1/auth", get(security::auth_status_handler))
        .route("/api/v1/auth/setup", post(security::setup_handler))
        .route("/api/v1/auth/sign-in", post(security::sign_in_handler))
        // A computer that joins has no login: it has a code that the owner made.
        .route(
            "/api/v1/arms/join",
            post(arms::join_handler).layer(DefaultBodyLimit::max(arms::MAX_JOIN_BYTES)),
        )
        // Nor has an arm: it has the token it got for the code.
        .route("/api/v1/arms/connect", get(arms::connect_handler))
        .route("/api/v1/arms/stream", get(arms::stream_handler))
        // `git` on an arm has that token too, and reads a space with it.
        .route(
            "/git/{space_id}/{*service}",
            any(space_git::space_git_handler),
        )
        // A service that sends events has no login: the signature of each request is checked.
        .route(
            "/webhooks/{token}",
            post(webhooks::webhook_handler).layer(DefaultBodyLimit::max(webhooks::MAX_BODY_BYTES)),
        )
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            security::check_request_source,
        ));

    api_router
        .fallback(static_assets::static_fallback_handler)
        .with_state(state)
}

fn proposal_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/spaces/{space_id}/proposals",
            get(proposals::list_proposals_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/proposals/{proposal_id}",
            get(proposals::get_proposal_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/proposals/{proposal_id}/apply",
            post(proposals::apply_proposal_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/proposals/{proposal_id}/reject",
            post(proposals::reject_proposal_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/proposals/{proposal_id}/steer",
            post(proposals::steer_proposal_handler),
        )
}
