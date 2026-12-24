//! Where a service sends its events. The one route without a login: anyone on the internet
//! can call it, so it does nothing before the signature of the request is checked, and it
//! says the same thing to everyone it refuses.

use std::collections::BTreeMap;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::Utc;

use crate::extensions::{load, verify_webhook, webhook_connection};
use crate::http::AppState;

/// The longest body that is read. An event of Slack is a few KiB.
pub(super) const MAX_BODY_BYTES: usize = 256 * 1024;

/// Checks the signature, then saves the request and answers at once: `receive` and the work
/// it starts come later, from what was saved. A setup challenge is echoed, and not saved.
pub(super) async fn webhook_handler(
    State(state): State<AppState>,
    Path(token): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let received = state.event_received.clone();
    let taken = tokio::task::spawn_blocking(move || take(&state, &token, &headers, &body)).await;
    match taken {
        Ok(Ok(Some(Taken::Challenge(challenge)))) => challenge.into_response(),
        Ok(Ok(Some(Taken::Saved))) => {
            received.notify_one();
            StatusCode::OK.into_response()
        }
        Ok(Ok(Some(Taken::Repeat))) => StatusCode::OK.into_response(),
        Ok(Ok(None)) => (StatusCode::UNAUTHORIZED, "unauthorized").into_response(),
        // The service sends it again. The caller is told nothing of what failed.
        Ok(Err(err)) => failed(format!("{err:#}")),
        Err(err) => failed(err.to_string()),
    }
}

fn failed(error: String) -> Response {
    tracing::error!(%error, "failed to take a webhook request");
    StatusCode::INTERNAL_SERVER_ERROR.into_response()
}

enum Taken {
    /// Plain text to answer with: the service checks that the address is ours.
    Challenge(String),
    Saved,
    /// The same request was saved before.
    Repeat,
}

/// None for every request that is refused, whatever the reason: no connection has the token,
/// the extension cannot be read or takes no webhook, the secret is missing, the signature or
/// the time is wrong, or the body is not text.
fn take(
    state: &AppState,
    token: &str,
    headers: &HeaderMap,
    body: &[u8],
) -> anyhow::Result<Option<Taken>> {
    let Some((space_id, id, connection)) =
        webhook_connection(&state.storage, &state.secrets, token)?
    else {
        return Ok(None);
    };
    let Some(webhook) = load(&state.data_dir, &id)
        .ok()
        .and_then(|extension| extension.manifest.webhook)
    else {
        return Ok(None);
    };
    let Some(secret) = connection.credentials.get(&webhook.secret) else {
        return Ok(None);
    };
    let Ok(verified) = verify_webhook(webhook.signing, secret, headers, body, Utc::now()) else {
        return Ok(None);
    };
    if let Some(challenge) = verified.challenge() {
        return Ok(Some(Taken::Challenge(challenge)));
    }
    let Ok(body) = std::str::from_utf8(body) else {
        return Ok(None);
    };
    // What `receive` reads. Only the body and the time are signed: the rest is as it came.
    let mut texts = BTreeMap::new();
    for (name, value) in headers {
        if let Ok(value) = value.to_str() {
            texts.insert(name.as_str(), value);
        }
    }
    let key = verified.delivery_key();
    let saved = state.storage.save_received_event(
        &space_id,
        &id,
        &key,
        &serde_json::to_string(&texts)?,
        body,
    )?;
    Ok(Some(match saved {
        true => Taken::Saved,
        false => Taken::Repeat,
    }))
}
