use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use tokio::time::timeout;

use super::parse::login_url_ready;
use crate::sandbox::{JobSandbox, Program, SandboxEnvironment};
use crate::vendor::{GUEST_AGY, GUEST_CLAUDE, add_harness};

/// A login program in its own sandbox, which stops when this is dropped.
pub struct CliLogin {
    program: Program,
    _sandbox: JobSandbox,
    output: String,
}

impl CliLogin {
    pub async fn start(data_dir: &Path, provider: &str) -> Result<Self> {
        let login = match provider {
            "claude" => format!("{GUEST_CLAUDE} auth login --claudeai"),
            "antigravity" => format!("{GUEST_AGY} acp --login --gemini-dir /auth/antigravity"),
            other => bail!("unsupported guest login provider {other}"),
        };
        let mut env = SandboxEnvironment::new(true);
        add_harness(data_dir, provider, &mut env)?;
        let sandbox = JobSandbox::start(data_dir, env).await?;
        Ok(Self {
            program: sandbox.spawn(&["sh", "-c", &format!("exec {login} 2>&1")])?,
            _sandbox: sandbox,
            output: String::new(),
        })
    }

    /// Reads until the program prints its sign-in page.
    pub async fn wait_for_url(&mut self, wait: Duration) -> Result<String> {
        let found = timeout(wait, async {
            while let Some(chunk) = self.program.output.recv().await {
                self.output.push_str(&String::from_utf8_lossy(&chunk));
                if let Some(url) = login_url_ready(&self.output) {
                    return Some(url);
                }
            }
            None
        });
        match found.await {
            Ok(Some(url)) => Ok(url),
            Ok(None) => bail!("{}", self.failure_message()),
            Err(_) => bail!("login did not print a sign-in URL"),
        }
    }

    pub fn write_code(&self, code: &str) -> Result<()> {
        let code = code.trim();
        if code.is_empty() {
            bail!("authorization code is empty");
        }
        let input = self.program.input.as_ref().context("login stdin missing")?;
        input
            .send(format!("{code}\n"))
            .context("the sign-in has ended")
    }

    /// Whether the program ended well, or `None` while it runs.
    pub async fn finished(&mut self) -> Option<bool> {
        if !self.program.finished() {
            return None;
        }
        Some(self.program.end().await.success)
    }

    pub fn failure_message(&mut self) -> String {
        while let Ok(chunk) = self.program.output.try_recv() {
            self.output.push_str(&String::from_utf8_lossy(&chunk));
        }
        login_failure_message(&self.output)
    }
}

/// Whether a harness has a login in its folder. Claude Code's own `auth status` reads the same file.
pub fn signed_in(provider: &str, auth: &Path) -> bool {
    match provider {
        "claude" => std::fs::read(auth.join(".credentials.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .is_some_and(|login| {
                login["claudeAiOauth"]["accessToken"]
                    .as_str()
                    .is_some_and(|token| !token.is_empty())
            }),
        "antigravity" => antigravity_token_path(auth).is_file(),
        _ => false,
    }
}

fn antigravity_token_path(gemini_dir: &Path) -> PathBuf {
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

fn login_failure_message(output: &str) -> String {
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
