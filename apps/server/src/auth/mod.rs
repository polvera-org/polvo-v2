use std::fs;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use chrono::{DateTime, Duration, Utc};
use http::HeaderMap;
use rand::RngCore;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use tokio::sync::Mutex;

pub const SESSION_COOKIE_NAME: &str = "polvo_session";
pub const PAIRING_TTL_SECONDS: i64 = 600;

#[derive(Debug, Clone)]
pub struct PairingState {
    pub code: String,
    pub expires_at: DateTime<Utc>,
    pub used: bool,
}

#[derive(Clone)]
pub struct AuthService {
    install_key: String,
    pairing: Arc<Mutex<PairingState>>,
    port: u16,
    dev_mode: bool,
}

impl AuthService {
    pub fn initialize(data_dir: &Path, port: u16, dev_mode: bool) -> Result<(Self, String)> {
        fs::create_dir_all(data_dir)
            .with_context(|| "failed to create data directory".to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(data_dir, fs::Permissions::from_mode(0o700));
        }

        let install_key = load_or_create_install_key(data_dir)?;
        let pairing_code = generate_pairing_code();
        let expires_at = Utc::now() + Duration::seconds(PAIRING_TTL_SECONDS);

        write_secret_file(&data_dir.join("pairing-code"), &format!("{pairing_code}\n"))?;

        let service = Self {
            install_key,
            pairing: Arc::new(Mutex::new(PairingState {
                code: pairing_code.clone(),
                expires_at,
                used: false,
            })),
            port,
            dev_mode,
        };

        Ok((service, pairing_code))
    }

    pub fn install_key(&self) -> &str {
        &self.install_key
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn dev_mode(&self) -> bool {
        self.dev_mode
    }

    pub fn verify_bearer(&self, token: &str) -> bool {
        constant_time_eq(token.as_bytes(), self.install_key.as_bytes())
    }

    pub async fn consume_pairing_code(&self, candidate: &str) -> bool {
        let mut state = self.pairing.lock().await;
        if state.used {
            return false;
        }
        if Utc::now() > state.expires_at {
            return false;
        }
        let trimmed = candidate.trim();
        if constant_time_eq(trimmed.as_bytes(), state.code.as_bytes()) {
            state.used = true;
            true
        } else {
            false
        }
    }

    pub fn is_allowed_host(&self, headers: &HeaderMap) -> bool {
        let Some(host_val) = headers.get(http::header::HOST) else {
            return false;
        };
        let Ok(host) = host_val.to_str() else {
            return false;
        };
        let expected_ip = format!("127.0.0.1:{}", self.port);
        let expected_lh = format!("localhost:{}", self.port);
        host.eq_ignore_ascii_case(&expected_ip) || host.eq_ignore_ascii_case(&expected_lh)
    }

    pub fn is_allowed_origin(&self, headers: &HeaderMap) -> bool {
        let Some(origin_val) = headers.get(http::header::ORIGIN) else {
            return true;
        };
        let Ok(origin) = origin_val.to_str() else {
            return false;
        };
        let allowed_ip = format!("http://127.0.0.1:{}", self.port);
        let allowed_lh = format!("http://localhost:{}", self.port);
        if origin.eq_ignore_ascii_case(&allowed_ip) || origin.eq_ignore_ascii_case(&allowed_lh) {
            return true;
        }
        if self.dev_mode && origin.eq_ignore_ascii_case("http://localhost:3000") {
            return true;
        }
        false
    }

    pub fn has_query_credentials(query: Option<&str>) -> bool {
        let Some(q) = query else {
            return false;
        };
        q.split('&').any(|pair| {
            let key = pair.split('=').next().unwrap_or("");
            matches!(key, "token" | "key" | "api_key" | "auth")
        })
    }

    pub fn extract_bearer(headers: &HeaderMap) -> Option<&str> {
        let value = headers.get(http::header::AUTHORIZATION)?.to_str().ok()?;
        value
            .strip_prefix("Bearer ")
            .or_else(|| value.strip_prefix("bearer "))
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    pub fn extract_session_cookie(headers: &HeaderMap) -> Option<String> {
        let cookie_header = headers.get(http::header::COOKIE)?.to_str().ok()?;
        for part in cookie_header.split(';') {
            let trimmed = part.trim();
            if let Some(val) = trimmed.strip_prefix(&format!("{SESSION_COOKIE_NAME}="))
                && !val.is_empty()
            {
                return Some(val.to_string());
            }
        }
        None
    }

    pub fn session_cookie_header(raw_token: &str) -> String {
        format!("{SESSION_COOKIE_NAME}={raw_token}; HttpOnly; SameSite=Strict; Path=/")
    }
}

pub fn generate_session_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

pub fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.ct_eq(b).into()
}

fn generate_install_key() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

fn generate_pairing_code() -> String {
    let mut bytes = [0u8; 6];
    rand::rng().fill_bytes(&mut bytes);
    let raw = hex::encode(bytes).to_uppercase();
    format!("{}-{}-{}", &raw[0..4], &raw[4..8], &raw[8..12])
}

fn load_or_create_install_key(data_dir: &Path) -> Result<String> {
    let key_path = data_dir.join("install.key");
    if key_path.exists() {
        let existing = fs::read_to_string(&key_path)
            .context("failed to read install.key")?
            .trim()
            .to_string();
        if !existing.is_empty() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&key_path, fs::Permissions::from_mode(0o600));
            }
            return Ok(existing);
        }
    }
    let key = generate_install_key();
    write_secret_file(&key_path, &format!("{key}\n"))?;
    Ok(key)
}

pub fn write_secret_file(path: &Path, content: &str) -> Result<()> {
    use std::io::Write;
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path).context("failed to open secret file")?;
    file.write_all(content.as_bytes())
        .context("failed to write secret file")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}
