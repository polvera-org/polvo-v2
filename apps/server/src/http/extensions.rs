//! A space connects an extension: its settings and its secrets.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::{Path, State};
use serde_json::{Value, json};

use crate::extensions::{Connection, Extension, connect, installed, load};
use crate::http::helpers::{Space, blocking};
use crate::http::{ApiError, ApiResult, AppState};
use crate::types::{
    API_VERSION, ActionInfo, ActionName, ConnectionState, CredentialFieldInfo, ExtensionId,
    ExtensionInfo, SettingFieldInfo, SpaceId, StoredExtensionConnection,
};

/// Every installed extension, with what this space saved for it. No secret is in the answer.
///
/// An extension that the space connected and whose folder is gone is listed too, with the
/// reason: its secrets are still here, and the owner must see them to remove them.
pub async fn list_extensions_handler(
    State(state): State<AppState>,
    space: Space,
) -> ApiResult<Value> {
    let extensions = blocking(move || {
        let mut found = installed(&state.data_dir).map_err(ApiError::internal)?;
        let connected = state.storage.connected_extensions(&space.id);
        for id in connected.map_err(ApiError::internal)? {
            // Every saved id was one when it was saved.
            if let Ok(id) = id.parse::<ExtensionId>()
                && !found.iter().any(|(listed, _)| *listed == id)
            {
                let missing = load(&state.data_dir, &id);
                found.push((id, missing));
            }
        }
        found.sort_by(|(a, _), (b, _)| a.cmp(b));
        Ok(found
            .into_iter()
            .map(|(id, extension)| info(&state, &space.id, id, extension))
            .collect::<Vec<_>>())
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
    let id = extension_id(&id)?;
    blocking(move || {
        let extension = load(&state.data_dir, &id)
            .map_err(|err| ApiError::fixable("invalid_extension", format!("{err:#}")))?;
        let before = saved(&state, &space.id, &id)
            .map_err(|err| ApiError::fixable("unreadable_connection", err))?;
        let connection = connect(&extension.manifest, before, sent)
            .map_err(|err| ApiError::fixable("invalid_connection", err))?;
        let json = |texts: &BTreeMap<String, String>| {
            serde_json::to_string(texts).map_err(ApiError::internal)
        };
        let stored = StoredExtensionConnection {
            settings_json: json(&connection.settings)?,
            encrypted_credentials: state
                .secrets
                .encrypt(&json(&connection.credentials)?)
                .map_err(|err| ApiError::failed("encryption_failed", err))?,
        };
        state
            .storage
            .save_extension_connection(&space.id, &id, &stored)
            .map_err(ApiError::internal)?;
        Ok(Json(info(&state, &space.id, id, Ok(extension))))
    })
    .await
}

/// Removes the connection, and with it the secrets. Also for an extension that is no longer
/// installed.
pub async fn disconnect_extension_handler(
    State(state): State<AppState>,
    space: Space,
    Path((_, id)): Path<(SpaceId, String)>,
) -> ApiResult<Value> {
    let id = extension_id(&id)?;
    let removed = state
        .storage
        .delete_extension_connection(&space.id, &id)
        .map_err(ApiError::internal)?;
    if !removed {
        return Err(ApiError::not_found(
            "not_connected",
            "The space has not connected this extension",
        ));
    }
    Ok(Json(json!({ "v": API_VERSION, "disconnected": id })))
}

fn extension_id(text: &str) -> Result<ExtensionId, ApiError> {
    text.parse()
        .map_err(|err: String| ApiError::invalid("invalid_extension_id", err))
}

/// What the space saved for the extension, with the secrets readable. Fails with words for
/// the owner.
fn saved(
    state: &AppState,
    space_id: &SpaceId,
    id: &ExtensionId,
) -> Result<Option<Connection>, String> {
    let unreadable = || {
        format!(
            "Polvo cannot read what this space saved for {id}. Remove the connection and connect again."
        )
    };
    let Some(stored) = state
        .storage
        .extension_connection(space_id, id)
        .map_err(|_| unreadable())?
    else {
        return Ok(None);
    };
    let texts = |json: &str| serde_json::from_str::<BTreeMap<String, String>>(json).ok();
    let credentials = state.secrets.decrypt(&stored.encrypted_credentials).ok();
    match (
        texts(&stored.settings_json),
        credentials.as_deref().and_then(texts),
    ) {
        (Some(settings), Some(credentials)) => Ok(Some(Connection {
            settings,
            credentials,
        })),
        _ => Err(unreadable()),
    }
}

fn info(
    state: &AppState,
    space_id: &SpaceId,
    id: ExtensionId,
    extension: anyhow::Result<Extension>,
) -> ExtensionInfo {
    let (connection, unreadable) = match saved(state, space_id, &id) {
        Ok(connection) => (connection, None),
        // It is connected, and the owner is told how to repair it.
        Err(err) => (Some(Connection::default()), Some(err)),
    };
    let state = match connection {
        Some(_) => ConnectionState::Connected,
        None => ConnectionState::NotConnected,
    };
    let mut connection = connection.unwrap_or_default();
    let mut info = ExtensionInfo {
        title: id.to_string(),
        state,
        credentials: Vec::new(),
        settings: Vec::new(),
        actions: Vec::new(),
        error: unreadable,
        id,
    };
    let manifest = match extension {
        Ok(extension) => extension.manifest,
        Err(err) => {
            info.error = Some(format!("{err:#}"));
            return info;
        }
    };
    info.title = manifest.title;
    for field in manifest.credentials {
        info.credentials.push(CredentialFieldInfo {
            set: connection.credentials.contains_key(&field.key),
            key: field.key,
            label: field.label,
        });
    }
    for field in manifest.settings {
        info.settings.push(SettingFieldInfo {
            value: connection.settings.remove(&field.key).unwrap_or_default(),
            key: field.key,
            label: field.label,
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
    info
}
