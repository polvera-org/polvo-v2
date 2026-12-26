//! What a space gave to connect an extension.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use anyhow::{Context, Result};
use serde::Deserialize;

use super::{Extension, Field, Manifest, load, runnable_action};
use crate::storage::{SecretStore, Storage};
use crate::types::{ActionInfo, ActionName, ExtensionId, SpaceId, StoredExtensionConnection};

/// The values of a space for one extension, by the keys of the manifest. Text only.
#[derive(Default, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Connection {
    #[serde(default)]
    pub settings: BTreeMap<String, String>,
    /// The secrets. Polvo keeps them encrypted and never sends them to the page.
    #[serde(default)]
    pub credentials: BTreeMap<String, String>,
}

/// Without the secrets, so that a log of a connection never holds one.
impl fmt::Debug for Connection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Connection")
            .field("settings", &self.settings)
            .field("credentials", &self.credentials.keys().collect::<Vec<_>>())
            .finish()
    }
}

/// The connection after the owner sent `sent`, for a first time (`before` is none) or as a
/// change. One rule for every value: a key that was not sent stays as it was, and an empty
/// text removes it. So a page changes a setting without knowing the secrets.
///
/// Refuses a key that the manifest does not have, and a connection without a credential that
/// is `needed`.
fn connect(
    manifest: &Manifest,
    before: Option<Connection>,
    sent: Connection,
) -> Result<Connection, String> {
    let connection = merge(manifest, before, sent)?;
    match needed(manifest, &connection.credentials) {
        Some(needed) => Err(needed),
        None => Ok(connection),
    }
}

/// [`connect`] without the last check: what a step of the setup saves can lack a credential.
fn merge(
    manifest: &Manifest,
    before: Option<Connection>,
    sent: Connection,
) -> Result<Connection, String> {
    let before = before.unwrap_or_default();
    let unknown = |kind: &str, key: &str| format!("{} has no {kind} `{key}`", manifest.title);
    let settings = values(&manifest.settings, before.settings, sent.settings)
        .map_err(|key| unknown("setting", &key))?;
    let credentials = values(&manifest.credentials, before.credentials, sent.credentials)
        .map_err(|key| unknown("credential", &key))?;
    Ok(Connection {
        settings,
        credentials,
    })
}

/// `<label> is needed` for the first credential of the manifest that is not in `credentials`.
/// A space is connected when it has given every one but the secret of the webhook, and a
/// manifest can gain one after that.
pub fn needed(manifest: &Manifest, credentials: &BTreeMap<String, String>) -> Option<String> {
    let missing =
        |field: &&Field| !manifest.is_optional(field) && !credentials.contains_key(&field.key);
    let field = manifest.credentials.iter().find(missing)?;
    Some(format!("{} is needed", field.label))
}

/// Why a connection was not read or not saved.
#[derive(Debug)]
pub enum ConnectionError {
    /// What the owner sent does not fit the manifest. Words for the owner.
    Refused(String),
    /// A row is there and Polvo cannot read it: it was encrypted by another install, or it
    /// is broken. Words for the owner.
    Unreadable(String),
    /// Polvo failed, and the owner can do nothing about it.
    Failed(anyhow::Error),
}

impl From<anyhow::Error> for ConnectionError {
    fn from(err: anyhow::Error) -> Self {
        Self::Failed(err)
    }
}

impl fmt::Display for ConnectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(why) | Self::Unreadable(why) => f.write_str(why),
            Self::Failed(err) => write!(f, "{err:#}"),
        }
    }
}

/// What the space saved for the extension, with the secrets readable, or none when the space
/// has not connected it.
pub fn saved_connection(
    storage: &Storage,
    secrets: &SecretStore,
    space_id: &SpaceId,
    id: &ExtensionId,
) -> Result<Option<Connection>, ConnectionError> {
    let stored = storage.extension_connection(space_id, id)?;
    let connected = stored.filter(|stored| stored.connected);
    connected
        .map(|stored| read_connection(secrets, id, &stored))
        .transpose()
}

/// What the space saved to connect the extension of `name`, if the action can run with it now.
/// One rule for everyone who runs an action for a space, the `action` step and the `run_action`
/// tool: the extension is connected, its connection is readable and has every credential that is `needed`, and
/// the extension has the action.
pub fn connection_for(
    storage: &Storage,
    secrets: &SecretStore,
    data_dir: &Path,
    space_id: &SpaceId,
    name: &ActionName,
) -> Result<Connection> {
    let connection = saved_connection(storage, secrets, space_id, &name.extension)
        .map_err(anyhow::Error::msg)?
        .with_context(|| {
            format!(
                "the extension {} is not connected in this space. The owner connects it in the settings",
                name.extension
            )
        })?;
    runnable_action(data_dir, name, &connection.credentials)?;
    Ok(connection)
}

/// The actions that the space can run now: those of every extension that `connection_for`
/// would not refuse. An extension that the space cannot use yet has none here, and a call of
/// one of its actions says why.
pub fn connected_actions(
    storage: &Storage,
    secrets: &SecretStore,
    data_dir: &Path,
    space_id: &SpaceId,
) -> Result<Vec<ActionInfo>> {
    let mut actions = Vec::new();
    for id in storage.connected_extensions(space_id)? {
        // One whose folder is gone, or that cannot be read, has no action to run.
        let Ok(id) = id.parse::<ExtensionId>() else {
            continue;
        };
        let Ok(extension) = load(data_dir, &id) else {
            continue;
        };
        let Ok(Some(connection)) = saved_connection(storage, secrets, space_id, &extension.id)
        else {
            continue;
        };
        if needed(&extension.manifest, &connection.credentials).is_some() {
            continue;
        }
        for (action, program) in extension.manifest.actions {
            if let Ok(name) = ActionName::of(&extension.id, &action) {
                let description = program.description;
                actions.push(ActionInfo { name, description });
            }
        }
    }
    actions.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(actions)
}

/// What a webhook path belongs to.
pub struct WebhookConnection {
    pub space_id: SpaceId,
    pub id: ExtensionId,
    /// What the space saved, with the secrets readable.
    pub saved: Connection,
    /// False while the owner sets the extension up. Only the service's check of the address is
    /// answered then.
    pub connected: bool,
    /// A request passed the check of its signature, with the secret that is saved.
    pub checked: bool,
    /// None passed yet, and one was refused.
    pub refused: bool,
}

/// The connection whose webhook path has this token, also one that is only being set up. None
/// when no connection has the token, and when the one that has it cannot be read.
pub fn webhook_connection(
    storage: &Storage,
    secrets: &SecretStore,
    token: &str,
) -> anyhow::Result<Option<WebhookConnection>> {
    let Some((space_id, id, stored)) = storage.connection_of_webhook(token)? else {
        return Ok(None);
    };
    // Every saved id was one when it was saved.
    let Ok(id) = id.parse::<ExtensionId>() else {
        return Ok(None);
    };
    match read_connection(secrets, &id, &stored) {
        Ok(saved) => Ok(Some(WebhookConnection {
            space_id,
            id,
            saved,
            connected: stored.connected,
            checked: stored.webhook_checked_at.is_some(),
            refused: stored.webhook_refused_at.is_some(),
        })),
        Err(err) => {
            tracing::warn!(%space_id, extension_id = %id, error = %err, "refused a webhook request: the connection cannot be read");
            Ok(None)
        }
    }
}

/// What a save is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Save {
    /// Connects, or changes the connection. Every credential that is `needed` must be there.
    Connection,
    /// Keeps a part before the space connects, and connects nothing. On a connection it is a
    /// change like any other.
    SetupStep,
}

/// Saves what the owner sent for the extension in the space: see `connect` and [`Save`]. A new
/// signing secret forgets whether the service's check of the address passed. Nothing else changes
/// or removes the connection between the read and the write.
pub fn save_connection(
    storage: &Storage,
    secrets: &SecretStore,
    space_id: &SpaceId,
    extension: &Extension,
    sent: Connection,
    save: Save,
) -> Result<(), ConnectionError> {
    storage.change_extension_connection(space_id, &extension.id, |before| {
        let was_connected = before.as_ref().is_some_and(|stored| stored.connected);
        let (checked_at, refused_at) = before.as_ref().map_or((None, None), |stored| {
            let (checked, refused) = (&stored.webhook_checked_at, &stored.webhook_refused_at);
            (checked.clone(), refused.clone())
        });
        let before = before
            .map(|stored| read_connection(secrets, &extension.id, &stored))
            .transpose()?;
        let manifest = &extension.manifest;
        let signing_secret = |connection: &Connection| {
            let webhook = manifest.webhook.as_ref()?;
            connection.credentials.get(&webhook.secret).cloned()
        };
        let old_secret = before.as_ref().and_then(signing_secret);
        let connected = was_connected || save == Save::Connection;
        let connection = match connected {
            true => connect(manifest, before, sent),
            false => merge(manifest, before, sent),
        }
        .map_err(ConnectionError::Refused)?;
        let same_secret = signing_secret(&connection) == old_secret;
        let json = |texts| serde_json::to_string(texts).map_err(anyhow::Error::from);
        Ok(StoredExtensionConnection {
            settings_json: json(&connection.settings)?,
            encrypted_credentials: secrets.encrypt(&json(&connection.credentials)?)?,
            connected,
            webhook_checked_at: checked_at.filter(|_| same_secret),
            webhook_refused_at: refused_at.filter(|_| same_secret),
        })
    })
}

/// A row, with its secrets readable. The one place that decrypts a connection.
pub fn read_connection(
    secrets: &SecretStore,
    id: &ExtensionId,
    stored: &StoredExtensionConnection,
) -> Result<Connection, ConnectionError> {
    let texts = |json: &str| serde_json::from_str::<BTreeMap<String, String>>(json).ok();
    let credentials = match stored.encrypted_credentials.as_str() {
        "" => Some("{}".to_string()),
        encrypted => secrets.decrypt(encrypted).ok(),
    };
    match (
        texts(&stored.settings_json),
        credentials.as_deref().and_then(texts),
    ) {
        (Some(settings), Some(credentials)) => Ok(Connection {
            settings,
            credentials,
        }),
        _ => Err(ConnectionError::Unreadable(format!(
            "Polvo cannot read what this space saved for {id}. Remove the connection and connect again."
        ))),
    }
}

/// The values of `fields` only: what the manifest no longer names is dropped. Fails with a
/// key that was sent and is not a field.
fn values(
    fields: &[Field],
    mut before: BTreeMap<String, String>,
    mut sent: BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, String> {
    let mut values = BTreeMap::new();
    for field in fields {
        let value = match sent.remove(&field.key) {
            Some(sent) => Some(sent.trim().to_string()),
            None => before.remove(&field.key),
        };
        if let Some(value) = value.filter(|value| !value.is_empty()) {
            values.insert(field.key.clone(), value);
        }
    }
    match sent.into_keys().next() {
        Some(unknown) => Err(unknown),
        None => Ok(values),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slack() -> Manifest {
        let text = "api: 0\ntitle: Slack\ncredentials: [{ key: bot_token, label: Bot token }]\nsettings: [{ key: channel, label: Channel }, { key: name, label: Name }]";
        serde_yaml::from_str(text).unwrap()
    }

    fn sent(settings: &[(&str, &str)], credentials: &[(&str, &str)]) -> Connection {
        let map = |pairs: &[(&str, &str)]| {
            let pairs = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string()));
            pairs.collect()
        };
        Connection {
            settings: map(settings),
            credentials: map(credentials),
        }
    }

    #[test]
    fn a_connection_needs_every_credential_and_no_setting() {
        let first = connect(&slack(), None, sent(&[], &[("bot_token", " xoxb-1 ")])).unwrap();
        assert_eq!(first, sent(&[], &[("bot_token", "xoxb-1")]));
        for without in [
            sent(&[("channel", "C1")], &[]),
            sent(&[], &[("bot_token", " ")]),
        ] {
            assert_eq!(
                connect(&slack(), None, without).unwrap_err(),
                "Bot token is needed"
            );
        }
    }

    #[test]
    fn what_is_not_sent_stays_and_an_empty_text_removes() {
        let before = sent(
            &[("channel", "C1"), ("name", "Polvo")],
            &[("bot_token", "xoxb-1")],
        );
        let change = sent(&[("channel", "C2"), ("name", "")], &[]);
        let after = connect(&slack(), Some(before.clone()), change).unwrap();
        assert_eq!(
            after,
            sent(&[("channel", "C2")], &[("bot_token", "xoxb-1")])
        );

        let new_token = sent(&[], &[("bot_token", "xoxb-2")]);
        let after = connect(&slack(), Some(before.clone()), new_token).unwrap();
        assert_eq!(after.credentials["bot_token"], "xoxb-2");
        assert_eq!(after.settings, before.settings);

        // The secret cannot be taken away from a connection: remove the connection for that.
        let no_token = sent(&[], &[("bot_token", "")]);
        assert!(connect(&slack(), Some(before), no_token).is_err());
    }

    #[test]
    fn the_debug_text_names_the_secrets_and_does_not_hold_them() {
        let text = format!(
            "{:?}",
            sent(&[("channel", "C1")], &[("bot_token", "xoxb-1")])
        );
        assert!(text.contains("C1") && text.contains("bot_token"), "{text}");
        assert!(!text.contains("xoxb-1"), "{text}");
    }

    #[test]
    fn a_key_that_the_manifest_does_not_have_is_refused_or_dropped() {
        let token = [("bot_token", "xoxb-1")];
        let refused = |sent| connect(&slack(), None, sent).unwrap_err();
        assert_eq!(
            refused(sent(&[("team", "T1")], &token)),
            "Slack has no setting `team`"
        );
        assert_eq!(
            refused(sent(&[], &[("bot_token", "x"), ("signing", "s")])),
            "Slack has no credential `signing`"
        );
        // Saved under an older manifest.
        let before = sent(&[("team", "T1")], &[("bot_token", "xoxb-1"), ("old", "s")]);
        let after = connect(&slack(), Some(before), Connection::default()).unwrap();
        assert_eq!(after, sent(&[], &token));
    }
}
