//! What the sandbox of one turn gets: its folders, variables and sign-ins.

use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use sandcrab_sdk::{HostMount, MountMode, MountPolicy, MountRoot};
use tracing::warn;

use crate::chat_folders::{self, GUEST_ATTACHMENTS};
use crate::sandbox::{IMAGE_PATH, MountEntry, SandboxEnvironment};
use crate::types::{ServiceCredentialSecret, SpaceId, ThreadId, variable_name};
use crate::vendor::{GUEST_TOOLS, gh_dir, tools_root};

pub(super) const GUEST_TASKS: &str = "/workspace/tasks";
pub(super) const GUEST_WORKFLOWS: &str = "/workspace/workflows";
/// The identity files of the agent that wait for the owner.
pub(super) const GUEST_WAITING: &str = "/workspace/waiting";
pub(super) const GUEST_HOME: &str = "/home/sandcrab";
/// The folders that Polvo mounts in a sandbox besides the projects.
const GUEST_FOLDERS: [&str; 10] = [
    GUEST_HOME,
    GUEST_TOOLS,
    "/workspace/wiki",
    GUEST_TASKS,
    GUEST_WORKFLOWS,
    "/workspace/self",
    GUEST_WAITING,
    GUEST_ATTACHMENTS,
    "/opt/polvo",
    "/auth",
];

#[derive(Debug, Clone)]
pub struct TurnEnvironment {
    pub sandbox: SandboxEnvironment,
    /// The host that Git is signed in to.
    pub git_host: Option<String>,
    /// How to use each service credential variable, without its secret.
    pub credentials: Vec<String>,
    /// The chat of the turn, if it holds a message from outside.
    pub outside_chat: Option<ThreadId>,
}

/// The home that every sandbox of a space has.
pub(crate) fn home_of(data_dir: &Path, space_id: &SpaceId) -> PathBuf {
    data_dir.join("homes").join(space_id.as_str())
}

impl TurnEnvironment {
    /// The home of the space and the tools that every sandbox has.
    pub fn new(data_dir: &Path, space_id: &SpaceId) -> Self {
        let home = home_of(data_dir, space_id);
        let tools = tools_root(data_dir);
        let prepared = std::fs::create_dir_all(&home)
            .and_then(|()| std::fs::create_dir_all(&tools))
            .and_then(|()| write_git_identity(&home));
        if let Err(err) = prepared {
            warn!(%space_id, error = %err, "the home of the space is not complete");
        }
        let mut env = SandboxEnvironment::new(true);
        env.mount(home, GUEST_HOME, MountMode::ReadWrite);
        env.mount(tools, GUEST_TOOLS, MountMode::ReadOnly);
        env.set("HOME", GUEST_HOME);
        env.set("NPM_CONFIG_PREFIX", format!("{GUEST_HOME}/.local"));
        // Cargo's own Git client does not use the login of the turn for private dependencies.
        env.set("CARGO_NET_GIT_FETCH_WITH_CLI", "true");
        env.set(
            "PATH",
            format!(
                "{GUEST_HOME}/.local/bin:{GUEST_HOME}/.cargo/bin:{GUEST_TOOLS}/{}:{IMAGE_PATH}",
                gh_dir()
            ),
        );
        Self {
            sandbox: env,
            git_host: None,
            credentials: Vec::new(),
            outside_chat: None,
        }
    }

    /// For a turn in a chat with a message from outside: what is in the home still runs, and nothing
    /// there changes. The tools here cannot start without a place to write, so they get one in the
    /// `/tmp` of the chat. Claude Code gets a folder of the chat too (`add_harness_of_turn`).
    pub fn set_outside_chat(&mut self, thread_id: &ThreadId) {
        self.outside_chat = Some(thread_id.clone());
        for mount in &mut self.sandbox.mounts {
            if mount.guest_path == Path::new(GUEST_HOME) {
                mount.mode = MountMode::ReadOnly;
            }
        }
        self.sandbox.set("NPM_CONFIG_CACHE", "/tmp/npm");
        self.sandbox
            .set("AGENT_BROWSER_SOCKET_DIR", "/tmp/agent-browser");
        self.sandbox
            .set("AGENT_BROWSER_SCREENSHOT_DIR", "/tmp/agent-browser");
        // Chrome does not start without a folder for its crash reports.
        self.sandbox.set("CHROME_CONFIG_HOME", "/tmp/chrome");
    }

    /// The `/tmp` of the chat and its attached files. Call it after the projects are mounted: a
    /// project can be in `/tmp`, and then `/tmp` is new in every turn.
    pub fn add_chat_folders(&mut self, data_dir: &Path, thread_id: &ThreadId) {
        let has_project = |m: &MountEntry| m.guest_path.starts_with("/tmp");
        if !self.sandbox.mounts.iter().any(has_project) {
            match chat_folders::create_tmp(data_dir, thread_id) {
                Ok(tmp) => self.sandbox.mount(tmp, "/tmp", MountMode::ReadWrite),
                Err(err) => warn!(%thread_id, error = %err, "the chat does not keep its /tmp"),
            }
        }
        let attachments = chat_folders::attachments(data_dir, thread_id);
        // Also without a file: the first one can come while the agent works, with a message for it.
        match std::fs::create_dir_all(&attachments) {
            Ok(()) => {
                (self.sandbox).mount(attachments, GUEST_ATTACHMENTS, MountMode::ReadOnly);
            }
            Err(err) => warn!(%thread_id, error = %err, "the agent does not get attached files"),
        }
    }

    /// Signs Git and gh in to one host. The token is only in a variable, never in a file.
    pub fn sign_in_to_git(&mut self, host: &str, username: &str, token: String) {
        // gh reads GH_TOKEN for github.com and ghe.com, and the other name for every other server.
        let token_name = if host == "github.com" || host.ends_with(".ghe.com") {
            "GH_TOKEN"
        } else {
            "GH_ENTERPRISE_TOKEN"
        };
        self.sandbox.set(token_name, token);
        if host != "github.com" {
            self.sandbox.set("GH_HOST", host);
        }
        let https = format!("https://{host}");
        let config = [
            (format!("credential.{https}.username"), username.to_string()),
            (
                format!("credential.{https}.helper"),
                format!("!f() {{ echo \"password=${token_name}\"; }}; f"),
            ),
            (format!("url.{https}/.insteadOf"), format!("git@{host}:")),
            (
                format!("url.{https}/.insteadOf"),
                format!("ssh://git@{host}/"),
            ),
        ];
        self.sandbox
            .set("GIT_CONFIG_COUNT", config.len().to_string());
        for (index, (key, value)) in config.into_iter().enumerate() {
            self.sandbox.set(&format!("GIT_CONFIG_KEY_{index}"), key);
            self.sandbox
                .set(&format!("GIT_CONFIG_VALUE_{index}"), value);
        }
        self.git_host = Some(host.to_string());
    }

    /// Puts a service credential in a variable named after its alias. A name in use keeps its value.
    pub fn add_credential(&mut self, credential: &ServiceCredentialSecret, secret: String) {
        let name = variable_name(&credential.alias);
        if self.sandbox.variables.contains_key(&name) {
            warn!(alias = %credential.alias, "the service credential is left out: its variable {name} is already in use");
            return;
        }
        let usage = match credential.scheme.as_str() {
            "basic" => format!("`Authorization: Basic` with the base64 of `${name}`"),
            "api_key_header" => match credential.header_name.trim() {
                "" => format!("`X-API-Key: ${name}`"),
                header => format!("`{header}: ${name}`"),
            },
            _ => format!("`Authorization: Bearer ${name}`"),
        };
        self.credentials.push(format!(
            "`{name}` is for {}. Send {usage}.",
            credential.upstream_origin
        ));
        self.sandbox.variables.insert(name, secret);
    }
}

/// Fails if a sandbox cannot or must not have `folder` at its real path. Sandcrab decides, so that
/// a turn never fails on a folder that this accepts.
pub fn check_project_folder(data_dir: &Path, folder: &Path) -> Result<()> {
    let root = MountRoot {
        path: folder.to_path_buf(),
        max_mode: MountMode::ReadWrite,
    };
    let mount = HostMount {
        guest_path: Some(folder.to_path_buf()),
        ..HostMount::new(folder, MountMode::ReadWrite)
    };
    data_dir
        .canonicalize()
        .map_err(Into::into)
        .and_then(|data_dir| MountPolicy::new(vec![root], vec![data_dir]))
        .and_then(|policy| policy.resolve(&[mount], &GUEST_FOLDERS.map(Path::new)))
        .with_context(|| {
            format!(
                "Agents cannot work in {}. The folder holds Polvo's data, is inside it, or has the path of a folder that the sandbox needs",
                folder.display()
            )
        })?;
    Ok(())
}

/// Names that Polvo sets for some turn. A service credential cannot use them.
pub fn is_reserved_variable(name: &str) -> bool {
    matches!(
        name,
        "HOME"
            | "PATH"
            | "NPM_CONFIG_PREFIX"
            | "NPM_CONFIG_CACHE"
            | "AGENT_BROWSER_SOCKET_DIR"
            | "AGENT_BROWSER_SCREENSHOT_DIR"
            | "CHROME_CONFIG_HOME"
            | "CARGO_NET_GIT_FETCH_WITH_CLI"
            | "GH_TOKEN"
            | "GH_ENTERPRISE_TOKEN"
            | "GH_HOST"
            | "DISABLE_AUTOUPDATER"
            | "DISABLE_UPDATES"
            | "CLAUDE_CONFIG_DIR"
            | "BASH_MAX_TIMEOUT_MS"
            | "AGY_CLI_DISABLE_AUTO_UPDATE"
    ) || name.starts_with("GIT_CONFIG_")
        || name.starts_with("CLAUDE_CODE_")
}

/// Gives a new home the owner's Git name and email, so commits carry them.
fn write_git_identity(home: &Path) -> std::io::Result<()> {
    let path = home.join(".gitconfig");
    // Agents write in this folder. A link they left here must not be followed.
    if path.symlink_metadata().is_ok() {
        return Ok(());
    }
    let (Some(name), Some(email)) = (host_git_config("user.name"), host_git_config("user.email"))
    else {
        return Ok(());
    };
    match File::create_new(&path) {
        Ok(mut file) => write!(file, "[user]\n\tname = {name}\n\temail = {email}\n"),
        Err(err) if err.kind() == ErrorKind::AlreadyExists => Ok(()),
        Err(err) => Err(err),
    }
}

/// A value of the host's global Git config, quoted for a config file.
fn host_git_config(key: &str) -> Option<String> {
    let output = Command::new("git")
        .args(["config", "--global", "--get", key])
        .output()
        .ok()?;
    let value = String::from_utf8(output.stdout).ok()?;
    let value = value.trim().replace('\\', "\\\\").replace('"', "\\\"");
    (!value.is_empty()).then(|| format!("\"{value}\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn credential(alias: &str, scheme: &str) -> ServiceCredentialSecret {
        ServiceCredentialSecret {
            alias: alias.to_string(),
            upstream_origin: "https://api.example.com".to_string(),
            scheme: scheme.to_string(),
            header_name: "X-Key".to_string(),
            encrypted_secret: String::new(),
        }
    }

    #[test]
    fn a_credential_never_replaces_a_variable_of_polvo() {
        let data = tempfile::TempDir::new().unwrap();
        let mut env = TurnEnvironment::new(data.path(), &"space".into());
        env.sign_in_to_git("github.com", "x-access-token", "git-secret".to_string());
        let path = env.sandbox.variables["PATH"].clone();

        env.add_credential(&credential("path", "bearer"), "a".to_string());
        env.add_credential(&credential("gh-token", "bearer"), "b".to_string());
        env.add_credential(&credential("my-api.key", "api_key_header"), "c".to_string());
        env.add_credential(&credential("2fa", "basic"), "d".to_string());

        assert_eq!(env.sandbox.variables["PATH"], path);
        assert_eq!(env.sandbox.variables["GH_TOKEN"], "git-secret");
        assert_eq!(env.sandbox.variables["MY_API_KEY"], "c");
        assert_eq!(env.sandbox.variables["_2FA"], "d");
        assert_eq!(
            env.credentials,
            [
                "`MY_API_KEY` is for https://api.example.com. Send `X-Key: $MY_API_KEY`.",
                "`_2FA` is for https://api.example.com. Send `Authorization: Basic` with the base64 of `$_2FA`.",
            ]
        );
    }

    #[test]
    fn every_variable_of_polvo_is_reserved() {
        let data = tempfile::TempDir::new().unwrap();
        let mut env = TurnEnvironment::new(data.path(), &"space".into());
        for host in ["github.com", "git.example.com"] {
            env.sign_in_to_git(host, "me", "secret".to_string());
        }
        env.set_outside_chat(&"chat".into());
        for harness in ["claude", "antigravity"] {
            crate::vendor::add_harness(data.path(), harness, &mut env.sandbox).unwrap();
        }
        for name in env.sandbox.variables.keys() {
            assert!(is_reserved_variable(name), "{name}");
        }
    }

    #[test]
    fn another_git_server_gets_its_own_gh_variables() {
        let data = tempfile::TempDir::new().unwrap();
        let mut env = TurnEnvironment::new(data.path(), &"space".into());
        env.sign_in_to_git("git.example.com", "me", "secret".to_string());
        assert_eq!(env.sandbox.variables["GH_HOST"], "git.example.com");
        assert_eq!(env.sandbox.variables["GH_ENTERPRISE_TOKEN"], "secret");
        assert!(!env.sandbox.variables.contains_key("GH_TOKEN"));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_an_agent_left_as_gitconfig_is_not_followed() {
        let data = tempfile::TempDir::new().unwrap();
        let home = data.path().join("homes/space");
        std::fs::create_dir_all(&home).unwrap();
        let outside = data.path().join("outside");
        std::os::unix::fs::symlink(&outside, home.join(".gitconfig")).unwrap();
        TurnEnvironment::new(data.path(), &"space".into());
        assert!(!outside.exists());
    }
}
