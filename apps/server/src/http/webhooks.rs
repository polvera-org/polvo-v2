//! Where a service sends its events. The one route without a login: anyone on the internet
//! can call it, so it does nothing before the signature of the request is checked, and it
//! says the same thing to everyone it refuses.

use std::collections::BTreeMap;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::Utc;

use crate::extensions::{
    SignatureError, WebhookConnection, load, verify_webhook, webhook_connection,
};
use crate::http::AppState;

/// The longest body that is read. An event of Slack is a few KiB.
pub(super) const MAX_BODY_BYTES: usize = 256 * 1024;

/// Checks the signature, then saves the request and answers at once: `receive` and the work
/// it starts come later, from what was saved. A setup challenge is echoed, and only its time is
/// saved. The page shows whether the service's check of the address passed.
pub(super) async fn webhook_handler(
    State(state): State<AppState>,
    Path(token): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let taken = tokio::task::spawn_blocking(move || take(&state, &token, &headers, &body)).await;
    match taken {
        Ok(Ok(Some(Taken::Challenge(challenge)))) => challenge.into_response(),
        Ok(Ok(Some(Taken::Saved | Taken::Checked))) => StatusCode::OK.into_response(),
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
    /// Now, or when the same request came before.
    Saved,
    /// The first signed request during a setup. It only shows that the address works.
    Checked,
}

/// None for every request that is refused, whatever the reason: no connection has the token, the
/// one that has it is only being set up and the address was checked already, the extension
/// cannot be read or takes no webhook, the secret is missing, the signature or the time is wrong,
/// or the body is not text.
fn take(
    state: &AppState,
    token: &str,
    headers: &HeaderMap,
    body: &[u8],
) -> anyhow::Result<Option<Taken>> {
    let Some(WebhookConnection {
        space_id,
        id,
        saved,
        connected,
        checked,
        refused,
    }) = webhook_connection(&state.storage, &state.secrets, token)?
    else {
        return Ok(None);
    };
    // The answer does not tell what is wrong with the owner's setup, so the log does.
    let extension = match load(&state.data_dir, &id) {
        Ok(extension) => extension,
        Err(err) => {
            tracing::warn!(%space_id, extension_id = %id, error = %format!("{err:#}"), "refused a webhook request: the extension cannot be loaded");
            return Ok(None);
        }
    };
    let Some(webhook) = extension.manifest.webhook else {
        return Ok(None);
    };
    let Some(secret) = saved.credentials.get(&webhook.secret) else {
        tracing::warn!(%space_id, extension_id = %id, "refused a webhook request: the connection has no signing secret");
        return Ok(None);
    };
    let verified = match verify_webhook(webhook.signing, secret, headers, body, Utc::now()) {
        Ok(verified) => verified,
        Err(err) => {
            // The service asked, and the owner saved another secret: the page says so.
            if err == SignatureError::InvalidSignature && !checked && !refused {
                state.storage.note_webhook_refusal(&space_id, &id)?;
            }
            // A webhook without a secret, or a wrong name in the manifest. No value is logged.
            if let SignatureError::MissingHeader(header) = &err {
                tracing::warn!(%space_id, extension_id = %id, %header, "refused a webhook request: the header of its signature is missing");
            }
            return Ok(None);
        }
    };
    let challenge = verified.challenge();
    // A signed event says the same as a check, for a connection that has none noted.
    if challenge.is_some() || !checked {
        state.storage.note_webhook_check(&space_id, &id)?;
    }
    if let Some(challenge) = challenge {
        return Ok(Some(Taken::Challenge(challenge)));
    }
    if !connected {
        // A service without a challenge sends something signed to see whether the address works,
        // such as GitHub's `ping`, and shows the answer to the owner.
        return Ok((!checked).then_some(Taken::Checked));
    }
    let Ok(body) = std::str::from_utf8(body) else {
        return Ok(None);
    };
    // What `receive` reads, and all that is kept: a proxy may have added its own secrets.
    let mut texts = BTreeMap::new();
    for name in verified
        .signed_headers()
        .into_iter()
        .chain(["content-type"])
    {
        if let Some(value) = headers.get(name).and_then(|value| value.to_str().ok()) {
            texts.insert(name, value);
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
    // Here and not in the handler, which is dropped when the caller hangs up during the save.
    if saved {
        state.turns.events_due.notify_one();
    }
    Ok(Some(Taken::Saved))
}
