//! The workflow runs that a chat started: the list for its cards, Stop and Retry.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Json;
use axum::extract::{Path, Query, State};
use sandcrab_workflow::{RunId, StepId, WorkflowError};
use serde::Deserialize;

use crate::http::helpers::Space;
use crate::http::{ApiError, ApiResult, AppState};
use crate::types::{
    API_VERSION, EventEnvelope, SpaceId, ThreadId, WorkflowRunResponse, WorkflowRunView,
    WorkflowRunsResponse,
};
use crate::workflows::{run_of, runs_of};

/// How long a stop request waits for the turns of the run's steps to end. The engine waits
/// without limit, and goes on stopping after the request has answered.
const STOP_LIMIT: Duration = Duration::from_secs(10);

/// The runs whose stop has not returned yet.
pub type StoppingRuns = Arc<Mutex<HashSet<RunId>>>;

#[derive(Deserialize)]
pub struct RunsQuery {
    origin_thread_id: ThreadId,
}

fn is_stopping(state: &AppState, id: &RunId) -> bool {
    let stopping = state.stopping_workflows.lock();
    stopping.unwrap_or_else(|e| e.into_inner()).contains(id)
}

fn refused(err: WorkflowError) -> ApiError {
    match err {
        WorkflowError::RunNotFound(_) | WorkflowError::StepNotFound(_) => {
            ApiError::not_found("workflow_run_not_found", err)
        }
        WorkflowError::NotRetryable(_) => ApiError::conflict("workflow_step_not_retryable", err),
        err => ApiError::internal(err),
    }
}

/// The run as the app shows it, if a chat of this space started it.
fn run_in_space(
    state: &AppState,
    space_id: &SpaceId,
    id: &RunId,
) -> Result<WorkflowRunView, ApiError> {
    let run = run_of(&state.turns, space_id, id).map_err(ApiError::internal)?;
    let mut run = run.ok_or_else(|| {
        ApiError::not_found(
            "workflow_run_not_found",
            "No such workflow run in this space",
        )
    })?;
    run.stopping = is_stopping(state, id);
    Ok(run)
}

fn answer(state: &AppState, space: &Space, id: &RunId) -> ApiResult<WorkflowRunResponse> {
    Ok(Json(WorkflowRunResponse {
        v: API_VERSION,
        space_id: space.id.clone(),
        run: run_in_space(state, &space.id, id)?,
    }))
}

/// Every workflow run that a chat started, oldest first.
pub async fn list_workflow_runs_handler(
    State(state): State<AppState>,
    space: Space,
    Query(query): Query<RunsQuery>,
) -> ApiResult<WorkflowRunsResponse> {
    let mut runs =
        runs_of(&state.turns, &space.id, &query.origin_thread_id).map_err(ApiError::internal)?;
    for run in &mut runs {
        run.stopping = is_stopping(&state, &run.id);
    }
    Ok(Json(WorkflowRunsResponse {
        v: API_VERSION,
        space_id: space.id,
        runs,
    }))
}

/// Stops a run: its running steps are cancelled, and it answers when their turns have ended.
/// Answers with `stopping: true` when that takes longer than the request waits.
pub async fn stop_workflow_run_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, id)): Path<(SpaceId, RunId)>,
) -> ApiResult<WorkflowRunResponse> {
    run_in_space(&state, &space.id, &id)?;
    let engine = state.workflows.clone();
    let stopping = state.stopping_workflows.clone();
    let mark = move |id: &RunId, on: bool| {
        let mut stopping = stopping.lock().unwrap_or_else(|e| e.into_inner());
        if on {
            stopping.insert(id.clone());
        } else {
            stopping.remove(id);
        }
    };
    mark(&id, true);
    // Its own task: the mark comes off when the stop has returned, whoever still waits for it.
    let stop = tokio::spawn({
        let (id, event_streams, space_id) = (
            id.clone(),
            state.storage.event_streams.clone(),
            space.id.clone(),
        );
        async move {
            let stopped = engine.cancel(&id).await;
            mark(&id, false);
            event_streams.publish(EventEnvelope::change(&space_id, "workflows.changed"));
            stopped
        }
    });
    match tokio::time::timeout(STOP_LIMIT, stop).await {
        Ok(Ok(Ok(()))) | Err(_) => answer(&state, &space, &id),
        Ok(Ok(Err(err))) => Err(refused(err)),
        Ok(Err(panic)) => Err(ApiError::internal(panic)),
    }
}

/// Tries a failed or stopped step again. The run goes on from there.
pub async fn retry_workflow_step_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, id, step)): Path<(SpaceId, RunId, StepId)>,
) -> ApiResult<WorkflowRunResponse> {
    if run_in_space(&state, &space.id, &id)?.stopping {
        return Err(ApiError::conflict(
            "workflow_run_stopping",
            "The run is still stopping. Try the step again in a moment.",
        ));
    }
    let retried = state.workflows.retry(&id, &step).await;
    retried.map_err(refused)?;
    answer(&state, &space, &id)
}
