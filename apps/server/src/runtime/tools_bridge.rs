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
use tokio::sync::{OwnedRwLockReadGuard, RwLock, watch};
use tracing::warn;
use uuid::Uuid;

use crate::arms::ConnectedArms;
use crate::runtime::TurnRequest;
use crate::runtime::crab::session::SANDBOX_STOP_LIMIT;
use crate::runtime::crab::{CrabRuntimeServices, cancelled};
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
    /// Each call that is at work holds this to read, until its tool has returned. Who holds it
    /// to write knows that no call of the turn is at work.
    calls: Arc<RwLock<()>>,
}

#[derive(Clone)]
pub struct ToolsBridge {
    grants: Arc<RwLock<HashMap<String, ToolsGrant>>>,
    storage: Storage,
    wiki_index: WikiIndexManager,
    secrets: SecretStore,
    data_dir: PathBuf,
    arms: ConnectedArms,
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
            arms: services.arms.clone(),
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
                calls: Arc::default(),
            },
        );
        handle
    }

    /// Takes the tools from a run, and waits until none of its calls is at work any more: an
    /// action of the run and its sandbox are gone then. Call it when the signal of the run
    /// has stopped them, which is when the run was cancelled or its signal is closed.
    pub async fn revoke_run(&self, run_id: &RunId) {
        let mut ended = Vec::new();
        self.grants.write().await.retain(|_, grant| {
            let stays = grant.turn.run_id != *run_id;
            if !stays {
                ended.push(grant.calls.clone());
            }
            stays
        });
        let all_returned = async {
            for calls in &ended {
                let _ = calls.write().await;
            }
        };
        // Only an action stops on the signal. Another tool that is slow is not waited for
        // longer than a sandbox gets to stop.
        if tokio::time::timeout(SANDBOX_STOP_LIMIT, all_returned)
            .await
            .is_err()
        {
            warn!(%run_id, "a tool call was still at work when its turn ended");
        }
    }

    /// The grant, and the hold of a call on it. No call starts after `revoke_run` took the
    /// grant away: both are found under the one lock.
    async fn lookup(&self, handle: &str) -> Option<(ToolsGrant, OwnedRwLockReadGuard<()>)> {
        let grants = self.grants.read().await;
        let grant = grants.get(handle)?.clone();
        let call = grant.calls.clone().read_owned().await;
        Some((grant, call))
    }
}

async fn list_tools(State(bridge): State<ToolsBridge>, Path(handle): Path<String>) -> Response {
    let Some((grant, _)) = bridge.lookup(&handle).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let is_main = caller_is_main_agent(
        &grant.space_root,
        &grant.turn.space_id,
        &grant.turn.agent_id,
    );
    let tools = tool_definitions(&bridge.storage, &grant.turn, is_main);
    Json(json!({ "tools": tools })).into_response()
}

async fn call_tool(
    State(bridge): State<ToolsBridge>,
    Path(handle): Path<String>,
    Json(body): Json<CallBody>,
) -> Response {
    let Some((grant, call)) = bridge.lookup(&handle).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    // The signal of this call. It closes when the turn stops, and also when this request is
    // dropped because the agent's side gave up on it: an action that nobody waits for is
    // stopped, and does not go on behind an agent that may call it again.
    let (stop, stopped) = watch::channel(false);
    let mut turn_stopped = grant.stopped.clone();
    // A tool may commit to the space repo, and `run_action` waits for its action.
    let mut tool = tokio::task::spawn_blocking(move || {
        // Held until the tool has returned, also when nobody waits for this request.
        let _call = call;
        let services = ToolServices {
            storage: &bridge.storage,
            wiki_index: &bridge.wiki_index,
            secrets: &bridge.secrets,
            data_dir: &bridge.data_dir,
            arms: &bridge.arms,
        };
        let (turn, root) = (&grant.turn, &grant.space_root);
        execute_turn_tool(turn, root, services, &stopped, &body.name, &body.arguments)
    });
    let outcome = tokio::select! {
        outcome = &mut tool => outcome,
        () = cancelled(&mut turn_stopped) => {
            drop(stop);
            tool.await
        }
    };
    match outcome {
        Ok(outcome) => {
            Json(json!({ "is_error": outcome.is_error, "output": outcome.output })).into_response()
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
