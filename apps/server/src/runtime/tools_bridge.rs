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

use crate::events::EventHub;
use crate::runtime::crab::context::{polvo_caller_tool_defs, polvo_team_tool_defs};
use crate::runtime::tools::{ScopedToolExtras, execute_scoped_tool_with};
use crate::spaces::create_agent::caller_is_main_agent;
use crate::storage::Storage;
use crate::wiki::WikiIndexManager;

const HANDLE_TTL: Duration = Duration::from_secs(60 * 30);

#[derive(Clone)]
struct ToolsGrant {
    space_id: String,
    agent_id: String,
    thread_id: String,
    run_id: String,
    space_root: PathBuf,
    expires_at: Instant,
}

#[derive(Clone)]
pub struct ToolsBridge {
    grants: Arc<RwLock<HashMap<String, ToolsGrant>>>,
    storage: Storage,
    wiki_index: WikiIndexManager,
    hub: EventHub,
    addr: SocketAddr,
}

#[derive(Debug, Deserialize)]
struct CallBody {
    name: String,
    #[serde(default)]
    arguments: Value,
}

impl ToolsBridge {
    pub async fn start(
        storage: Storage,
        wiki_index: WikiIndexManager,
        hub: EventHub,
    ) -> Result<Self> {
        let grants = Arc::new(RwLock::new(HashMap::new()));
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .context("failed to bind Polvo tools bridge")?;
        let addr = listener.local_addr()?;
        let bridge = Self {
            grants,
            storage,
            wiki_index,
            hub,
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

    pub async fn mint(
        &self,
        space_id: &str,
        agent_id: &str,
        thread_id: &str,
        run_id: &str,
        space_root: PathBuf,
    ) -> String {
        let handle = format!("tools_{}", Uuid::new_v4().simple());
        self.grants.write().await.insert(
            handle.clone(),
            ToolsGrant {
                space_id: space_id.to_string(),
                agent_id: agent_id.to_string(),
                thread_id: thread_id.to_string(),
                run_id: run_id.to_string(),
                space_root,
                expires_at: Instant::now() + HANDLE_TTL,
            },
        );
        handle
    }

    pub async fn revoke_run(&self, run_id: &str) {
        self.grants
            .write()
            .await
            .retain(|_, grant| grant.run_id != run_id);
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
    let mut tools = polvo_caller_tool_defs();
    if caller_is_main_agent(&grant.space_root, &grant.space_id, &grant.agent_id) {
        tools.extend(polvo_team_tool_defs());
    }
    Json(json!({ "tools": tools })).into_response()
}

async fn call_tool(
    State(bridge): State<ToolsBridge>,
    Path(handle): Path<String>,
    Json(body): Json<CallBody>,
) -> Response {
    let Some(grant) = bridge.lookup(&handle).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !caller_is_main_agent(&grant.space_root, &grant.space_id, &grant.agent_id)
        && is_team_tool(&body.name)
    {
        return Json(json!({
            "is_error": true,
            "output": { "error": "main_agent_required", "message": "Only the current main agent can use this tool" }
        }))
        .into_response();
    }
    let outcome = execute_scoped_tool_with(
        &grant.space_id,
        &grant.space_root,
        &grant.agent_id,
        &bridge.wiki_index,
        &body.name,
        &body.arguments,
        ScopedToolExtras {
            storage: Some(&bridge.storage),
            thread_id: Some(&grant.thread_id),
            run_id: Some(&grant.run_id),
            hub: Some(&bridge.hub),
            runtime: crate::plans::installed_plan_runtime(),
        },
    );
    Json(json!({ "is_error": outcome.is_error, "output": outcome.output })).into_response()
}

fn is_team_tool(name: &str) -> bool {
    matches!(
        name,
        "list_agents" | "create_agent" | "submit_plan" | "delegate_task" | "revise_plan"
    )
}
