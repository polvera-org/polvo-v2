use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::RwLock;
use uuid::Uuid;

use crate::runtime::TurnRequest;
use crate::runtime::tools::{ScopedToolExtras, execute_scoped_tool_with, tool_definitions};
use crate::spaces::create_agent::caller_is_main_agent;
use crate::storage::Storage;
use crate::types::RunId;
use crate::wiki::WikiIndexManager;

const HANDLE_TTL: Duration = Duration::from_secs(60 * 30);

#[derive(Clone)]
struct ToolsGrant {
    turn: TurnRequest,
    space_root: PathBuf,
    expires_at: Instant,
}

#[derive(Clone)]
pub struct ToolsBridge {
    grants: Arc<RwLock<HashMap<String, ToolsGrant>>>,
    storage: Storage,
    wiki_index: WikiIndexManager,
    addr: SocketAddr,
}

#[derive(Debug, Deserialize)]
struct CallBody {
    name: String,
    #[serde(default)]
    arguments: Value,
}

impl ToolsBridge {
    pub async fn start(storage: Storage, wiki_index: WikiIndexManager) -> Result<Self> {
        let grants = Arc::new(RwLock::new(HashMap::new()));
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .context("failed to bind Polvo tools bridge")?;
        let addr = listener.local_addr()?;
        let bridge = Self {
            grants,
            storage,
            wiki_index,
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

    pub fn guest_base_url(&self) -> String {
        format!("http://host.docker.internal:{}", self.port())
    }

    pub fn host_base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port())
    }

    pub async fn mint(&self, turn: &TurnRequest, space_root: PathBuf) -> String {
        let handle = format!("tools_{}", Uuid::new_v4().simple());
        self.grants.write().await.insert(
            handle.clone(),
            ToolsGrant {
                turn: turn.clone(),
                space_root,
                expires_at: Instant::now() + HANDLE_TTL,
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
        let grant = self.grants.read().await.get(handle).cloned()?;
        if grant.expires_at <= Instant::now() {
            self.grants.write().await.remove(handle);
            return None;
        }
        Some(grant)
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
    // A tool may commit to the space repo.
    let outcome = tokio::task::spawn_blocking(move || {
        execute_scoped_tool_with(
            &grant.turn.space_id,
            &grant.space_root,
            &grant.turn.agent_id,
            &bridge.wiki_index,
            &body.name,
            &body.arguments,
            ScopedToolExtras {
                storage: Some(&bridge.storage),
                thread_id: Some(&grant.turn.thread_id),
                run_id: Some(&grant.turn.run_id),
                plans: grant.turn.plans.as_ref(),
            },
        )
    })
    .await;
    match outcome {
        Ok(outcome) => {
            Json(json!({ "is_error": outcome.is_error, "output": outcome.output })).into_response()
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
