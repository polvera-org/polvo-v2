//! The owner decides what the events of a connected extension start, and who may start it.
//!
//! Every change answers with all the rules, as `GET …/events` does. No agent reaches these routes:
//! they need the owner's login.

use axum::extract::{Path, Query, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use serde::Deserialize;

use crate::http::extensions::{check_owners, extension_id, not_connected, readable};
use crate::http::helpers::{Space, blocking};
use crate::http::{ApiError, ApiResult, AppState};
use crate::types::{
    API_VERSION, AgentId, ApproveWorkflowRequest, EventName, EventRules, EventSubscription,
    ExtensionEventsResponse, ExtensionId, OpenToEveryoneRequest, SenderId, SpaceId,
    SubscriptionInfo, SubscriptionState, WorkflowName, WorkflowReview,
};
use crate::workflows::{NotApproved, approved_workflow, review};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/spaces/{space_id}/extensions/{extension_id}/events",
            get(get_events_handler).patch(open_to_everyone_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/extensions/{extension_id}/events/{event}/workflows/{workflow}",
            get(review_workflow_handler)
                .put(approve_workflow_handler)
                .delete(turn_workflow_off_handler),
        )
        .route(
            "/api/v1/spaces/{space_id}/extensions/{extension_id}/allowlist/{sender}",
            put(allow_sender_handler).delete(remove_sender_handler),
        )
}

async fn get_events_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, id)): Path<(SpaceId, String)>,
) -> ApiResult<ExtensionEventsResponse> {
    let id = extension_id(&id)?;
    blocking(move || events_of(&state, &space, &id)).await
}

/// Opens the extension to everyone, or closes it again.
async fn open_to_everyone_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, id)): Path<(SpaceId, String)>,
    Json(sent): Json<OpenToEveryoneRequest>,
) -> ApiResult<ExtensionEventsResponse> {
    let id = extension_id(&id)?;
    check_owners(&id)?;
    blocking(move || {
        let storage = &state.storage;
        connected(storage.set_open_to_everyone(&space.id, &id, sent.open_to_everyone))?;
        events_of(&state, &space, &id)
    })
    .await
}

#[derive(Deserialize)]
struct ReviewQuery {
    agent_id: AgentId,
}

/// What the owner reads before a workflow is turned on for an event, or approved again.
async fn review_workflow_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, id, event, workflow)): Path<(SpaceId, String, String, String)>,
    Query(query): Query<ReviewQuery>,
) -> ApiResult<WorkflowReview> {
    let (event, workflow) = subscription_key(&id, &event, &workflow)?;
    blocking(move || {
        check_declared(&state, &space, &event)?;
        reviewed(&state, &space, &workflow, &query.agent_id).map(Json)
    })
    .await
}

/// Turns a workflow on for an event, or approves it again. The owner sends the hash of what they
/// read, so a file that changed in between is not approved.
async fn approve_workflow_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, id, event, workflow)): Path<(SpaceId, String, String, String)>,
    Json(sent): Json<ApproveWorkflowRequest>,
) -> ApiResult<ExtensionEventsResponse> {
    let (event, workflow) = subscription_key(&id, &event, &workflow)?;
    blocking(move || {
        check_declared(&state, &space, &event)?;
        let now = reviewed(&state, &space, &workflow, &sent.agent_id)?;
        if now.sha256 != sent.sha256 {
            return Err(ApiError::conflict(
                "workflow_changed",
                format!("workflows/{workflow}.yaml changed since you read it. Read it again"),
            ));
        }
        let subscription = EventSubscription {
            event,
            workflow,
            agent_id: sent.agent_id,
            approved_sha256: now.sha256,
        };
        let storage = &state.storage;
        let agents: Vec<AgentId> = now.agents.into_iter().map(|agent| agent.id).collect();
        connected(storage.save_event_subscription(&space.id, &subscription, &agents))?;
        // Events may have waited for this.
        state.turns.events_due.notify_one();
        events_of(&state, &space, &subscription.event.extension)
    })
    .await
}

/// Also for an event that the extension no longer has.
async fn turn_workflow_off_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, id, event, workflow)): Path<(SpaceId, String, String, String)>,
) -> ApiResult<ExtensionEventsResponse> {
    let (event, workflow) = subscription_key(&id, &event, &workflow)?;
    blocking(move || {
        let storage = &state.storage;
        storage
            .delete_event_subscription(&space.id, &event, &workflow)
            .map_err(ApiError::internal)?;
        // Or for this one, which no longer holds their conversation.
        state.turns.events_due.notify_one();
        events_of(&state, &space, &event.extension)
    })
    .await
}

/// Puts a sender on the allowlist: the Allow button of a refused one, or an id typed in.
async fn allow_sender_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, id, sender)): Path<(SpaceId, String, String)>,
) -> ApiResult<ExtensionEventsResponse> {
    let (id, sender) = (extension_id(&id)?, sender_id(&sender)?);
    blocking(move || {
        connected(state.storage.allow_sender(&space.id, &id, &sender))?;
        events_of(&state, &space, &id)
    })
    .await
}

async fn remove_sender_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, id, sender)): Path<(SpaceId, String, String)>,
) -> ApiResult<ExtensionEventsResponse> {
    let (id, sender) = (extension_id(&id)?, sender_id(&sender)?);
    blocking(move || {
        let storage = &state.storage;
        storage
            .delete_sender(&space.id, &id, &sender)
            .map_err(ApiError::internal)?;
        events_of(&state, &space, &id)
    })
    .await
}

fn events_of(
    state: &AppState,
    space: &Space,
    id: &ExtensionId,
) -> ApiResult<ExtensionEventsResponse> {
    let rules = state.storage.event_rules(&space.id, id);
    let rules = rules
        .map_err(ApiError::internal)?
        .ok_or_else(not_connected)?;
    let token = state.storage.webhook_token(&space.id, id);
    let token = token.map_err(ApiError::internal)?;
    Ok(Json(ExtensionEventsResponse {
        v: API_VERSION,
        subscriptions: subscriptions_of(state, space, &rules).map_err(ApiError::internal)?,
        webhook_url: token.and_then(|token| state.auth.webhook_url(&token)),
        rules,
    }))
}

/// Whether an event of an extension cannot start its workflow now: one that is on is not what the
/// owner approved or cannot run, or an event waits. False for an extension that is not connected.
pub(super) fn are_events_stuck(
    state: &AppState,
    space: &Space,
    id: &ExtensionId,
) -> anyhow::Result<bool> {
    let Some(rules) = state.storage.event_rules(&space.id, id)? else {
        return Ok(false);
    };
    Ok(rules.waiting_error.is_some()
        || subscriptions_of(state, space, &rules)?
            .iter()
            .any(|on| on.state != SubscriptionState::Approved))
}

fn subscriptions_of(
    state: &AppState,
    space: &Space,
    rules: &EventRules,
) -> anyhow::Result<Vec<SubscriptionInfo>> {
    let storage = &state.storage;
    let subscriptions = rules.subscriptions.iter().map(|subscription| {
        let approved = approved_workflow(&state.turns, &space.id, &space.root, subscription);
        let (state, error) = match approved {
            Ok(_) => (SubscriptionState::Approved, None),
            Err(NotApproved::Changed) => (SubscriptionState::Changed, None),
            Err(NotApproved::Unusable(why)) => (SubscriptionState::Unusable, Some(why)),
        };
        let (event, workflow) = (&subscription.event, &subscription.workflow);
        Ok(SubscriptionInfo {
            event_waits: state != SubscriptionState::Approved
                && storage.has_event_for(&space.id, event, workflow)?,
            event: event.clone(),
            workflow: workflow.clone(),
            agent_id: subscription.agent_id.clone(),
            state,
            error,
        })
    });
    subscriptions.collect()
}

fn reviewed(
    state: &AppState,
    space: &Space,
    workflow: &WorkflowName,
    agent_id: &AgentId,
) -> Result<WorkflowReview, ApiError> {
    review(&state.turns, &space.id, &space.root, workflow, agent_id)
        .map_err(|err| ApiError::fixable("invalid_workflow", format!("{err:#}")))
}

/// The answer of a change that saves nothing for an extension that is not connected.
fn connected(saved: anyhow::Result<bool>) -> Result<(), ApiError> {
    match saved.map_err(ApiError::internal)? {
        true => Ok(()),
        false => Err(not_connected()),
    }
}

fn subscription_key(
    id: &str,
    event: &str,
    workflow: &str,
) -> Result<(EventName, WorkflowName), ApiError> {
    let id = extension_id(id)?;
    let event: EventName = event
        .parse()
        .map_err(|err: String| ApiError::invalid("invalid_event", err))?;
    if event.extension != id {
        return Err(ApiError::invalid(
            "invalid_event",
            format!("{event} is not an event of {id}"),
        ));
    }
    let workflow = workflow
        .parse()
        .map_err(|err: String| ApiError::invalid("invalid_workflow_name", err))?;
    Ok((event, workflow))
}

/// An event is one of the manifest. Those of Polvo's own extension are also the ones of the
/// space's schedules.
fn check_declared(state: &AppState, space: &Space, event: &EventName) -> Result<(), ApiError> {
    let id = &event.extension;
    let manifest = readable(state, id)?.manifest;
    let mut names = manifest.events.keys();
    let in_manifest = names.any(|name| EventName::of(id, name).as_ref() == Ok(event));
    let of_schedule = || -> anyhow::Result<bool> {
        let schedules = state.storage.schedules(&space.id)?;
        Ok(id.is_polvo() && schedules.iter().any(|schedule| schedule.event == *event))
    };
    match in_manifest || of_schedule().map_err(ApiError::internal)? {
        true => Ok(()),
        false => Err(ApiError::fixable(
            "invalid_event",
            format!("{} has no event {event}", manifest.title),
        )),
    }
}

fn sender_id(text: &str) -> Result<SenderId, ApiError> {
    text.parse()
        .map_err(|err: String| ApiError::invalid("invalid_sender", err))
}
