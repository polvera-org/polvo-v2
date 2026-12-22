use std::io::ErrorKind;
use std::path::Path;

use crate::spaces::schema::atomic_write;
use crate::types::OwnerProfile;

/// The profile of the owner, in the data folder.
const PROFILE_FILE: &str = "profile.json";

/// A file that cannot be read gives the defaults, so it never stops the app or a turn.
pub fn read_owner_profile(data_dir: &Path) -> OwnerProfile {
    let parsed = match std::fs::read(data_dir.join(PROFILE_FILE)) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|err| err.to_string()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(OwnerProfile::default()),
        Err(err) => Err(err.to_string()),
    };
    parsed.unwrap_or_else(|error| {
        tracing::warn!(%error, "could not read {PROFILE_FILE}; using the defaults");
        OwnerProfile::default()
    })
}

pub fn save_owner_profile(data_dir: &Path, profile: &OwnerProfile) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(profile)?;
    atomic_write(&data_dir.join(PROFILE_FILE), text.as_bytes())
}
