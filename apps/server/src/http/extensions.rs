//! A space connects an extension: its settings and its secrets.

use axum::Json;
use axum::extract::{Path, State};
use serde_json::{Value, json};

use crate::extensions::{
    Connection, ConnectionError, Extension, Save, installed, load, needed, read_connection,
    save_connection, setup,
};
use crate::http::extension_events::are_events_stuck;
use crate::http::helpers::{Space, blocking};
use crate::http::{ApiError, ApiResult, AppState};
use crate::types::{
    API_VERSION, ActionInfo, ActionName, ConnectionState, CredentialFieldInfo, EventInfo,
    EventName, ExtensionId, ExtensionInfo, SettingFieldInfo, SpaceId,
};

/// Every installed extension, with what this space saved for it. No secret is in the answer.
///
/// An extension that the space connected or set up and whose folder is gone is listed too, with
/// the reason: its secrets are still here, and the owner must see them to remove them.
pub async fn list_extensions_handler(
    State(state): State<AppState>,
    space: Space,
) -> ApiResult<Value> {
    let extensions = blocking(move || {
        let mut found = installed(&state.data_dir).map_err(ApiError::internal)?;
        let saved = state.storage.saved_extensions(&space.id);
        for (id, _) in saved.map_err(ApiError::internal)? {
            // Every saved id was one when it was saved.
            if let Ok(id) = id.parse::<ExtensionId>()
                && !found.iter().any(|(listed, _)| *listed == id)
            {
                let missing = load(&state.data_dir, &id);
                found.push((id, missing));
            }
        }
        found.sort_by(|(a, _), (b, _)| a.cmp(b));
        let infos = found
            .into_iter()
            .map(|(id, extension)| info(&state, &space, id, extension));
        infos.collect::<Result<Vec<_>, _>>()
    })
    .await?;
    Ok(Json(json!({ "v": API_VERSION, "extensions": extensions })))
}

/// Connects the extension in the space, or changes its connection. A value that is not sent
/// stays as it was, so the page never needs a secret back.
pub async fn connect_extension_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, id)): Path<(SpaceId, String)>,
    Json(sent): Json<Connection>,
) -> ApiResult<ExtensionInfo> {
    save(state, space, id, sent, Save::Connection).await
}

/// A step of the setup, before the space connects: keeps what is sent, and gives the extension its
/// webhook address. So the service can check the address before it gives the last secret.
pub async fn set_up_extension_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, id)): Path<(SpaceId, String)>,
    Json(sent): Json<Connection>,
) -> ApiResult<ExtensionInfo> {
    save(state, space, id, sent, Save::SetupStep).await
}

async fn save(
    state: AppState,
    space: Space,
    id: String,
    sent: Connection,
    save: Save,
) -> ApiResult<ExtensionInfo> {
    let id = extension_id(&id)?;
    check_owners(&id)?;
    blocking(move || {
        let extension = readable(&state, &id)?;
        save_connection(
            &state.storage,
            &state.secrets,
            &space.id,
            &extension,
            sent,
            save,
        )
        .map_err(not_saved)?;
        Ok(Json(info(&state, &space, id, Ok(extension))?))
    })
    .await
}

/// Removes the connection, or what was set up for one, and with it the secrets. Also for an
/// extension that is no longer installed.
pub async fn disconnect_extension_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, id)): Path<(SpaceId, String)>,
) -> ApiResult<Value> {
    let id = extension_id(&id)?;
    check_owners(&id)?;
    let removed = state
        .storage
        .delete_extension_connection(&space.id, &id)
        .map_err(ApiError::internal)?;
    if !removed {
        return Err(not_connected());
    }
    Ok(Json(json!({ "v": API_VERSION, "disconnected": id })))
}

pub(super) fn readable(state: &AppState, id: &ExtensionId) -> Result<Extension, ApiError> {
    load(&state.data_dir, id)
        .map_err(|err| ApiError::fixable("invalid_extension", format!("{err:#}")))
}

/// Whether the connection is the owner's to change, close or remove. That of Polvo's own extension
/// takes nothing from outside: it holds nothing they gave, and nobody to keep out. Removed or not
/// open to everyone, it would drop Polvo's events.
pub(super) fn check_owners(id: &ExtensionId) -> Result<(), ApiError> {
    match id.is_polvo() {
        true => Err(ApiError::conflict(
            "always_connected",
            "Polvo's own events are part of every space. Turn their workflows off instead",
        )),
        false => Ok(()),
    }
}

pub(super) fn not_connected() -> ApiError {
    ApiError::not_found(
        "not_connected",
        "The space has not connected this extension",
    )
}

pub(super) fn extension_id(text: &str) -> Result<ExtensionId, ApiError> {
    text.parse()
        .map_err(|err: String| ApiError::invalid("invalid_extension_id", err))
}

fn not_saved(err: ConnectionError) -> ApiError {
    match err {
        ConnectionError::Refused(why) => ApiError::fixable("invalid_connection", why),
        ConnectionError::Unreadable(why) => ApiError::fixable("unreadable_connection", why),
        ConnectionError::Failed(err) => ApiError::internal(err),
    }
}

fn info(
    app: &AppState,
    space: &Space,
    id: ExtensionId,
    extension: anyhow::Result<Extension>,
) -> Result<ExtensionInfo, ApiError> {
    let stored = app.storage.extension_connection(&space.id, &id);
    let stored = stored.map_err(ApiError::internal)?;
    let state = match &stored {
        Some(stored) if stored.connected => ConnectionState::Connected,
        Some(_) => ConnectionState::InSetup,
        None => ConnectionState::NotConnected,
    };
    let read = stored
        .as_ref()
        .map(|stored| read_connection(&app.secrets, &id, stored));
    let (mut connection, error) = match read.transpose() {
        Ok(connection) => (connection.unwrap_or_default(), None),
        // The row is there, and the owner is told how to repair it.
        Err(ConnectionError::Unreadable(why)) => (Connection::default(), Some(why)),
        Err(err) => return Err(ApiError::internal(err)),
    };
    let unreadable = error.is_some();
    let mut info = ExtensionInfo {
        title: id.to_string(),
        state,
        credentials: Vec::new(),
        settings: Vec::new(),
        actions: Vec::new(),
        events: Vec::new(),
        takes_webhooks: false,
        has_schedules: id.is_polvo(),
        removable: !id.is_polvo(),
        events_stuck: are_events_stuck(app, space, &id).map_err(ApiError::internal)?,
        webhook_url: None,
        webhook_checked_at: None,
        webhook_refused_at: None,
        setup: None,
        setup_error: None,
        error,
        id,
    };
    let manifest = match extension {
        Ok(extension) => {
            match setup(&extension) {
                Ok(setup) => info.setup = setup,
                Err(err) => info.setup_error = Some(format!("{err:#}")),
            }
            extension.manifest
        }
        Err(err) => {
            info.error = Some(format!("{err:#}"));
            return Ok(info);
        }
    };
    // The manifest gained a credential after the space connected: no action runs until the
    // owner gives it.
    if info.state == ConnectionState::Connected && info.error.is_none() {
        info.error = needed(&manifest, &connection.credentials);
    }
    info.title = manifest.title.clone();
    info.takes_webhooks = manifest.webhook.is_some();
    if info.takes_webhooks {
        let token = app.storage.webhook_token(&space.id, &info.id);
        let token = token.map_err(ApiError::internal)?;
        info.webhook_url = token.and_then(|token| app.auth.webhook_url(&token));
        if let Some(stored) = stored {
            info.webhook_checked_at = stored.webhook_checked_at;
            info.webhook_refused_at = stored.webhook_refused_at;
        }
    }
    for (event, spec) in &manifest.events {
        // The manifest was read, so the name is one.
        if let Ok(name) = EventName::of(&info.id, event) {
            info.events.push(EventInfo {
                name,
                description: spec.description.clone(),
            });
        }
    }
    // Nothing can be saved over a connection that cannot be read, so it has no fields to fill in.
    let (credentials, settings) = match unreadable {
        true => Default::default(),
        false => (&manifest.credentials[..], &manifest.settings[..]),
    };
    for field in credentials {
        info.credentials.push(CredentialFieldInfo {
            set: connection.credentials.contains_key(&field.key),
            optional: manifest.is_optional(field),
            prefix: field.prefix.clone(),
            key: field.key.clone(),
            label: field.label.clone(),
            help: field.help.clone(),
        });
    }
    for field in settings {
        info.settings.push(SettingFieldInfo {
            value: connection.settings.remove(&field.key).unwrap_or_default(),
            key: field.key.clone(),
            label: field.label.clone(),
            help: field.help.clone(),
        });
    }
    for (action, program) in manifest.actions {
        // The manifest was read, so the name is one.
        if let Ok(name) = ActionName::of(&info.id, &action) {
            info.actions.push(ActionInfo {
                name,
                description: program.description,
            });
        }
    }
    Ok(info)
}
