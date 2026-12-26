use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use argon2::Argon2;
use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use http::HeaderMap;
use rand::RngCore;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use tokio::sync::Mutex;
use url::Url;

pub const SESSION_COOKIE_NAME: &str = "polvo_session";
/// How long a browser stays signed in.
pub const SESSION_DAYS: i64 = 30;
pub const MIN_PASSWORD_CHARS: usize = 8;
const PASSWORD_FILE: &str = "password-hash";
const PAIRING_FILE: &str = "pairing-code";
/// Tells a running Polvo to forget the wrong tries. The next try deletes it.
const RESET_WAIT_FILE: &str = "reset-sign-in-wait";
const FIRST_WAIT: Duration = Duration::from_millis(250);
const LONGEST_WAIT: Duration = Duration::from_secs(60);

/// The result of a try with a password or the code of an arm. `W` says why it was wrong.
#[derive(Debug, PartialEq, Eq)]
pub enum Attempt<W> {
    Accepted,
    Wrong(W),
    /// Wrong tries came too fast. The next one may come after this.
    TooSoon(Duration),
}

/// Wrong tries in a row, from anyone.
struct Failures {
    count: u32,
    retry_at: Instant,
}

impl Failures {
    fn none() -> Self {
        Self {
            count: 0,
            retry_at: Instant::now(),
        }
    }
}

#[derive(Clone)]
pub struct AuthService {
    install_key: String,
    pairing_code: String,
    data_dir: PathBuf,
    port: u16,
    dev_mode: bool,
    public_url: Option<Url>,
    /// One count for everyone, so a guesser with many addresses gains nothing.
    failures: Arc<Mutex<Failures>>,
}

impl AuthService {
    pub fn initialize(data_dir: &Path, port: u16, dev_mode: bool) -> Result<Self> {
        fs::create_dir_all(data_dir)
            .with_context(|| "failed to create data directory".to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(data_dir, fs::Permissions::from_mode(0o700));
        }

        let service = Self {
            install_key: load_or_create_install_key(data_dir)?,
            pairing_code: generate_pairing_code(),
            data_dir: data_dir.to_path_buf(),
            port,
            dev_mode,
            public_url: None,
            failures: Arc::new(Mutex::new(Failures::none())),
        };
        let pairing_file = data_dir.join(PAIRING_FILE);
        if service.password_set() {
            let _ = fs::remove_file(pairing_file);
        } else {
            write_secret_file(&pairing_file, &format!("{}\n", service.pairing_code))?;
        }
        Ok(service)
    }

    /// The address people open Polvo at, through a proxy. Host and Origin checks also accept it.
    pub fn with_public_url(mut self, url: Option<Url>) -> Self {
        self.public_url = url;
        self
    }

    /// The public address as a browser names an origin, and as `polvo arm` keeps a hub's address.
    pub fn public_origin(&self) -> Option<String> {
        let url = self.public_url.as_ref()?;
        Some(url.origin().ascii_serialization())
    }

    /// Where a service sends its events: the path of the connection with this token, at the
    /// public address. None without one, since no service can reach this machine then.
    pub fn webhook_url(&self, token: &str) -> Option<String> {
        Some(format!("{}/webhooks/{token}", self.public_origin()?))
    }

    pub fn install_key(&self) -> &str {
        &self.install_key
    }

    /// The code that claims Polvo on the first run. It works only while there is no password.
    pub fn pairing_code(&self) -> Option<&str> {
        (!self.password_set()).then_some(self.pairing_code.as_str())
    }

    pub fn password_set(&self) -> bool {
        self.data_dir.join(PASSWORD_FILE).is_file()
    }

    pub fn verify_bearer(&self, token: &str) -> bool {
        constant_time_eq(token.as_bytes(), self.install_key.as_bytes())
    }

    pub fn is_pairing_code(&self, candidate: &str) -> bool {
        self.pairing_code()
            .is_some_and(|code| constant_time_eq(candidate.trim().as_bytes(), code.as_bytes()))
    }

    pub fn verify_password(&self, password: &str) -> Result<bool> {
        let path = self.data_dir.join(PASSWORD_FILE);
        let stored = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(err) => return Err(err).context("failed to read the password file"),
        };
        let hash = PasswordHash::new(stored.trim())
            .map_err(|err| anyhow::anyhow!("the password file is damaged: {err}"))?;
        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &hash)
            .is_ok())
    }

    /// Saves the hash of a new password and retires the pairing code.
    pub fn set_password(&self, password: &str) -> Result<()> {
        let salt = SaltString::generate(&mut OsRng);
        let hash = Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map_err(|err| anyhow::anyhow!("failed to hash the password: {err}"))?;
        write_secret_file(&self.data_dir.join(PASSWORD_FILE), &format!("{hash}\n"))?;
        let _ = fs::remove_file(self.data_dir.join(PAIRING_FILE));
        Ok(())
    }

    /// Runs `check` unless wrong tries came too fast, from anyone. Its inner error is a wrong
    /// secret. Tries run one at a time, so parallel requests wait for each other.
    pub async fn attempt<W: Send + 'static>(
        &self,
        check: impl FnOnce() -> Result<Result<(), W>> + Send + 'static,
    ) -> Result<Attempt<W>> {
        let mut failures = self.failures.lock().await;
        let reset = fs::remove_file(self.data_dir.join(RESET_WAIT_FILE)).is_ok();
        if reset || failures.retry_at.elapsed() >= LONGEST_WAIT {
            *failures = Failures::none();
        }
        let now = Instant::now();
        if now < failures.retry_at {
            return Ok(Attempt::TooSoon(failures.retry_at - now));
        }
        let checked = tokio::task::spawn_blocking(check)
            .await
            .context("the check stopped")??;
        let Err(wrong) = checked else {
            *failures = Failures::none();
            return Ok(Attempt::Accepted);
        };
        failures.count += 1;
        failures.retry_at = Instant::now() + wait_after(failures.count);
        Ok(Attempt::Wrong(wrong))
    }

    pub fn is_allowed_host(&self, headers: &HeaderMap) -> bool {
        let Some(host) = headers
            .get(http::header::HOST)
            .and_then(|v| v.to_str().ok())
        else {
            return false;
        };
        let loopback = [
            format!("127.0.0.1:{}", self.port),
            format!("localhost:{}", self.port),
        ];
        loopback.iter().any(|h| host.eq_ignore_ascii_case(h))
            || self
                .public_url
                .as_ref()
                .is_some_and(|url| host.eq_ignore_ascii_case(&url_authority(url)))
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
        self.public_url
            .as_ref()
            .is_some_and(|url| origin.eq_ignore_ascii_case(&url.origin().ascii_serialization()))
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

    /// The password of HTTP Basic, the one way in which `git` sends a secret. The user is ignored.
    pub fn extract_basic_password(headers: &HeaderMap) -> Option<String> {
        let value = headers.get(http::header::AUTHORIZATION)?.to_str().ok()?;
        let (scheme, encoded) = value.split_once(' ')?;
        if !scheme.eq_ignore_ascii_case("basic") {
            return None;
        }
        let decoded = String::from_utf8(BASE64_STANDARD.decode(encoded.trim()).ok()?).ok()?;
        let (_user, password) = decoded.split_once(':')?;
        Some(password.to_string())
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

    /// The cookie of a new session. An empty token with no age ends the session in the browser.
    pub fn session_cookie_header(&self, raw_token: &str) -> String {
        let max_age = if raw_token.is_empty() {
            0
        } else {
            SESSION_DAYS * 24 * 60 * 60
        };
        let secure = match &self.public_url {
            Some(url) if url.scheme() == "https" => "; Secure",
            _ => "",
        };
        format!(
            "{SESSION_COOKIE_NAME}={raw_token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={max_age}{secure}"
        )
    }
}

/// Deletes the password, so the next start ends every session and prints a pairing code.
/// Returns `false` if there was no password.
pub fn reset_password(data_dir: &Path) -> Result<bool> {
    match fs::remove_file(data_dir.join(PASSWORD_FILE)) {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(err).context("failed to delete the password file"),
    }
}

/// Ends the wait after wrong passwords, also in a Polvo that is running.
pub fn reset_sign_in_wait(data_dir: &Path) -> Result<()> {
    fs::write(data_dir.join(RESET_WAIT_FILE), "").context("failed to write to the data directory")
}

/// `host` or `host:port`, as a browser sends it in `Host`.
fn url_authority(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_string(),
    }
}

/// 250 ms after the first wrong try, twice as long after each next one, at most a minute.
fn wait_after(failures: u32) -> Duration {
    let doublings = failures.saturating_sub(1).min(16);
    (FIRST_WAIT * 2u32.pow(doublings)).min(LONGEST_WAIT)
}

/// A long random secret, for a browser's session or an arm.
pub fn generate_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

pub fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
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

/// A code with 48 random bits, short enough to type.
pub fn generate_pairing_code() -> String {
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

/// Writes a file that only this user can read. A crash leaves the old file or the new one.
pub fn write_secret_file(path: &Path, content: &str) -> Result<()> {
    use std::io::Write;
    let mut temp_name = path
        .file_name()
        .context("secret file has no name")?
        .to_owned();
    temp_name.push(".tmp");
    let temp = path.with_file_name(temp_name);
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(&temp).context("failed to open secret file")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // The mode above applies only to a new file.
        fs::set_permissions(&temp, fs::Permissions::from_mode(0o600))
            .context("failed to protect secret file")?;
    }
    file.write_all(content.as_bytes())
        .context("failed to write secret file")?;
    file.sync_all().context("failed to write secret file")?;
    fs::rename(&temp, path).context("failed to replace secret file")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_doubles_from_a_quarter_second_to_a_minute() {
        assert_eq!(wait_after(1), Duration::from_millis(250));
        assert_eq!(wait_after(2), Duration::from_millis(500));
        assert_eq!(wait_after(5), Duration::from_secs(4));
        assert_eq!(wait_after(9), LONGEST_WAIT);
        assert_eq!(wait_after(u32::MAX), LONGEST_WAIT);
    }
}
