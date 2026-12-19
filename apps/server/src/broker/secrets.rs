use std::path::Path;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use rand::RngCore;

/// Host-protected AES-256-GCM secret store backed by a `0600` 32-byte key file outside Git.
#[derive(Clone)]
pub struct SecretStore {
    key: [u8; 32],
}

impl SecretStore {
    pub fn open_or_create(data_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(data_dir)?;
        let key_path = data_dir.join("secret.key");
        let key = if key_path.is_file() {
            let raw = std::fs::read(&key_path)
                .with_context(|| format!("failed to read {}", key_path.display()))?;
            let decoded = B64
                .decode(String::from_utf8_lossy(&raw).trim())
                .context("corrupted secret.key")?;
            if decoded.len() != 32 {
                bail!("secret.key must decode to 32 bytes");
            }
            let mut arr = [0u8; 32];
            arr.copy_from_slice(&decoded);
            arr
        } else {
            let mut arr = [0u8; 32];
            rand::rng().fill_bytes(&mut arr);
            let encoded = B64.encode(arr);
            std::fs::write(&key_path, encoded.as_bytes())
                .with_context(|| format!("failed to write {}", key_path.display()))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o600));
            }
            arr
        };

        Ok(Self { key })
    }

    pub fn encrypt(&self, plaintext: &str) -> Result<String> {
        let cipher = Aes256Gcm::new_from_slice(&self.key)
            .map_err(|_| anyhow::anyhow!("invalid AES-256-GCM key"))?;
        let mut nonce_bytes = [0u8; 12];
        rand::rng().fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);
        let ciphertext = cipher
            .encrypt(nonce, plaintext.as_bytes())
            .map_err(|_| anyhow::anyhow!("secret encryption failed"))?;
        let mut combined = Vec::with_capacity(12 + ciphertext.len());
        combined.extend_from_slice(&nonce_bytes);
        combined.extend_from_slice(&ciphertext);
        Ok(format!("v1:{}", B64.encode(combined)))
    }

    pub fn decrypt(&self, encoded: &str) -> Result<String> {
        let payload = encoded
            .strip_prefix("v1:")
            .ok_or_else(|| anyhow::anyhow!("unsupported ciphertext version"))?;
        let combined = B64.decode(payload).context("invalid base64 ciphertext")?;
        if combined.len() < 13 {
            bail!("ciphertext too short");
        }
        let (nonce_bytes, ct) = combined.split_at(12);
        let cipher = Aes256Gcm::new_from_slice(&self.key)
            .map_err(|_| anyhow::anyhow!("invalid AES-256-GCM key"))?;
        let plain = cipher
            .decrypt(Nonce::from_slice(nonce_bytes), ct)
            .map_err(|_| anyhow::anyhow!("secret decryption failed"))?;
        String::from_utf8(plain).context("decrypted secret is not valid UTF-8")
    }
}
