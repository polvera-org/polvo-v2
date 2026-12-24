use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::{RwLock, watch};
use uuid::Uuid;

use crate::runtime::TurnRequest;
use crate::runtime::crab::CrabRuntimeServices;
use crate::runtime::tools::{ToolServices, execute_turn_tool, tool_definitions};
use crate::spaces::create_agent::caller_is_main_agent;
use crate::storage::{SecretStore, Storage};
use crate::types::RunId;
use crate::wiki::WikiIndexManager;

#[derive(Clone)]
struct ToolsGrant {
    turn: TurnRequest,
    space_root: PathBuf,
    /// The signal of the turn's run: a tool that waits stops with the turn.
    stopped: watch::Receiver<bool>,
}

#[derive(Clone)]
pub struct ToolsBridge {
    grants: Arc<RwLock<HashMap<String, ToolsGrant>>>,
    storage: Storage,
    wiki_index: WikiIndexManager,
    secrets: SecretStore,
    data_dir: PathBuf,
    addr: SocketAddr,
}

#[derive(Debug, Deserialize)]
struct CallBody {
    name: String,
    #[serde(default)]
    arguments: Value,
}

impl ToolsBridge {
    pub async fn start(services: &CrabRuntimeServices) -> Result<Self> {
        let grants = Arc::new(RwLock::new(HashMap::new()));
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .context("failed to bind Polvo tools bridge")?;
        let addr = listener.local_addr()?;
        let bridge = Self {
            grants,
            storage: services.storage.clone(),
            wiki_index: services.wiki_index.clone(),
            secrets: services.secrets.clone(),
            data_dir: services.data_dir.clone(),
            addr,
        };
        let app = Router::new()
            .route("/{handle}/tools", get(list_tools))
            .route("/{handle}/call", post(call_tool))
            .with_state(bridge.clone());
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Ok(bridge)
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    /// `stopped` turns true when the turn is cancelled, and closes when the turn is over.
    pub async fn mint(
        &self,
        turn: &TurnRequest,
        space_root: PathBuf,
        stopped: watch::Receiver<bool>,
    ) -> String {
        let handle = format!("tools_{}", Uuid::new_v4().simple());
        self.grants.write().await.insert(
            handle.clone(),
            ToolsGrant {
                turn: turn.clone(),
                space_root,
                stopped,
            },
        );
        handle
    }

    pub async fn revoke_run(&self, run_id: &RunId) {
        self.grants
            .write()
            .await
            .retain(|_, grant| grant.turn.run_id != *run_id);
    }

    async fn lookup(&self, handle: &str) -> Option<ToolsGrant> {
        self.grants.read().await.get(handle).cloned()
    }
}

async fn list_tools(State(bridge): State<ToolsBridge>, Path(handle): Path<String>) -> Response {
    let Some(grant) = bridge.lookup(&handle).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let is_main = caller_is_main_agent(
        &grant.space_root,
        &grant.turn.space_id,
        &grant.turn.agent_id,
    );
    Json(json!({ "tools": tool_definitions(is_main) })).into_response()
}

async fn call_tool(
    State(bridge): State<ToolsBridge>,
    Path(handle): Path<String>,
    Json(body): Json<CallBody>,
) -> Response {
    let Some(grant) = bridge.lookup(&handle).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    // A tool may commit to the space repo, and `run_action` waits for its action.
    let outcome = tokio::task::spawn_blocking(move || {
        let services = ToolServices {
            storage: &bridge.storage,
            wiki_index: &bridge.wiki_index,
            secrets: &bridge.secrets,
            data_dir: &bridge.data_dir,
        };
        let (turn, root, stopped) = (&grant.turn, &grant.space_root, &grant.stopped);
        execute_turn_tool(turn, root, services, stopped, &body.name, &body.arguments)
    })
    .await;
    match outcome {
        Ok(outcome) => {
            Json(json!({ "is_error": outcome.is_error, "output": outcome.output })).into_response()
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
