-- What a space gave to connect an extension: a row is the connection, and removing it removes
-- the secrets. The settings are a JSON object of texts. The credentials are one too, encrypted
-- as one secret with the key of the install, like the secret of a provider account.
CREATE TABLE extension_connections (
    space_id TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    extension_id TEXT NOT NULL, -- the folder name in extensions/
    settings_json TEXT NOT NULL,
    encrypted_credentials TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (space_id, extension_id)
);
