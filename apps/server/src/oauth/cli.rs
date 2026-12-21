use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::Mutex;
use tokio::time::timeout;

use super::parse::login_url_ready;
use crate::vendor::Container;

pub struct CliLogin {
    child: Child,
    /// Removed with the login, when it ends or is cancelled.
    _container: Container,
    pub stdin: ChildStdin,
    pub output: Arc<Mutex<String>>,
}

impl CliLogin {
    pub fn finished(&mut self) -> Option<std::process::ExitStatus> {
        self.child.try_wait().ok().flatten()
    }

    pub async fn output_text(&self) -> String {
        self.output.lock().await.clone()
    }
}

pub fn find_bin(name: &str) -> Option<PathBuf> {
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let home = std::env::var_os("HOME")?;
    let candidate = PathBuf::from(home).join(".local/bin").join(name);
    candidate.is_file().then_some(candidate)
}

pub async fn spawn_login_owned(
    program: &Path,
    args: &[String],
    container: Container,
) -> Result<CliLogin> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = cmd
        .spawn()
        .with_context(|| format!("failed to start {}", program.display()))?;
    let stdin = child.stdin.take().context("login stdin missing")?;
    let stdout = child.stdout.take().context("login stdout missing")?;
    let stderr = child.stderr.take().context("login stderr missing")?;
    let output = Arc::new(Mutex::new(String::new()));
    spawn_reader(stdout, output.clone());
    spawn_reader(stderr, output.clone());
    Ok(CliLogin {
        child,
        _container: container,
        stdin,
        output,
    })
}

fn spawn_reader(
    mut stream: impl AsyncReadExt + Unpin + Send + 'static,
    output: Arc<Mutex<String>>,
) {
    tokio::spawn(async move {
        let mut buf = vec![0u8; 1024];
        loop {
            match stream.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => output
                    .lock()
                    .await
                    .push_str(&String::from_utf8_lossy(&buf[..n])),
            }
        }
    });
}

pub async fn wait_for_url(output: &Arc<Mutex<String>>, wait: Duration) -> Result<String> {
    let found = timeout(wait, async {
        loop {
            if let Some(url) = login_url_ready(&output.lock().await) {
                return url;
            }
            tokio::time::sleep(Duration::from_millis(120)).await;
        }
    })
    .await;
    found.map_err(|_| anyhow::anyhow!("login did not print a sign-in URL"))
}

pub async fn write_code(stdin: &mut ChildStdin, code: &str) -> Result<()> {
    let trimmed = code.trim();
    if trimmed.is_empty() {
        bail!("authorization code is empty");
    }
    stdin.write_all(trimmed.as_bytes()).await?;
    stdin.write_all(b"\n").await?;
    stdin.flush().await?;
    Ok(())
}

pub async fn claude_logged_in(claude: &Path, config_dir: &Path) -> bool {
    let output = Command::new(claude)
        .args(["auth", "status"])
        .env("CLAUDE_CONFIG_DIR", config_dir)
        .output()
        .await;
    claude_status_logged_in(output.ok().as_ref().map(|o| o.stdout.as_slice()))
}

pub async fn claude_guest_logged_in(data_dir: &Path) -> bool {
    if !crate::vendor::payload_ready(data_dir) {
        return false;
    }
    let args = super::guest::docker_claude_status_argv(data_dir);
    let output = Command::new("docker").args(&args).output().await;
    claude_status_logged_in(output.ok().as_ref().map(|o| o.stdout.as_slice()))
}

fn claude_status_logged_in(stdout: Option<&[u8]>) -> bool {
    stdout
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(bytes).ok())
        .and_then(|v| v.get("loggedIn").and_then(|b| b.as_bool()))
        .unwrap_or(false)
}

pub fn antigravity_guest_ready(gemini_dir: &Path) -> bool {
    antigravity_token_path(gemini_dir).is_file()
}

pub fn antigravity_token_path(gemini_dir: &Path) -> PathBuf {
    gemini_dir
        .join("antigravity-cli")
        .join("antigravity-oauth-token")
}

pub fn antigravity_logged_in(gemini_dir: &Path, started_at: std::time::SystemTime) -> bool {
    if antigravity_token_path(gemini_dir).is_file() {
        return true;
    }
    let log_dir = gemini_dir.join("antigravity-cli").join("log");
    let Ok(entries) = std::fs::read_dir(log_dir) else {
        return false;
    };
    entries
        .flatten()
        .any(|entry| log_reports_success(&entry.path(), started_at))
}

fn log_reports_success(path: &Path, started_at: std::time::SystemTime) -> bool {
    let Ok(meta) = path.metadata() else {
        return false;
    };
    if meta.modified().ok().is_none_or(|mtime| mtime < started_at) {
        return false;
    }
    std::fs::read_to_string(path)
        .ok()
        .is_some_and(|text| text.contains("authentication completed successfully"))
}

pub fn login_failure_message(output: &str) -> String {
    let line = output
        .lines()
        .rev()
        .map(clean_login_line)
        .find(|line| !line.is_empty() && !line.contains("https://"))
        .unwrap_or_else(|| "Sign-in did not finish".to_string());
    line.chars().take(220).collect()
}

fn clean_login_line(line: &str) -> String {
    let stripped = strip_ansi(line);
    let trimmed = stripped.trim();
    trimmed
        .rsplit_once("Paste code here if prompted >")
        .map(|(_, rest)| rest.trim())
        .unwrap_or(trimmed)
        .to_string()
}

fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for next in chars.by_ref() {
                    if next.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        if ch != '\r' {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{antigravity_logged_in, login_failure_message};
    use std::time::{Duration, SystemTime};

    #[test]
    fn antigravity_success_requires_a_fresh_login_log() {
        let dir = tempfile::tempdir().unwrap();
        let log_dir = dir.path().join("antigravity-cli").join("log");
        std::fs::create_dir_all(&log_dir).unwrap();
        let log = log_dir.join("acp-login.log");
        std::fs::write(&log, "authentication completed successfully\n").unwrap();
        let started = SystemTime::now() + Duration::from_secs(2);
        assert!(!antigravity_logged_in(dir.path(), started));
        assert!(antigravity_logged_in(
            dir.path(),
            SystemTime::now() - Duration::from_secs(2)
        ));
    }

    #[test]
    fn login_failure_message_skips_urls() {
        let message = login_failure_message("visit https://example.test/login\ncouldn't log in\n");
        assert_eq!(message, "couldn't log in");
    }

    #[test]
    fn login_failure_message_strips_claude_prompt() {
        let message = login_failure_message(
            "Paste code here if prompted > Couldn't log in: That code wasn't accepted.\n",
        );
        assert_eq!(message, "Couldn't log in: That code wasn't accepted.");
    }
}
