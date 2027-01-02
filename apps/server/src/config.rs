//! Every setting of the server. Each comes from its flag, an environment variable or the `.env`
//! file of the data directory, in that order. `polvo --help` prints the list.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::builder::NonEmptyStringValueParser;
use clap::{Args, Subcommand, ValueEnum, value_parser};
use directories::ProjectDirs;
use url::{Host, Url};

pub const DEFAULT_MODEL: &str = "subq-savant-latest";
pub const DEFAULT_CLAUDE_COMMAND_LIMIT_MINUTES: u32 = 30;

/// The variables without a flag, for the end of `polvo --help`.
pub const MORE_VARIABLES: &str = "\
Only as environment variables:
  SUBQ_API_KEY             SubQ key for agents without a model account
  POLVO_SANDBOX_CPUS       The most CPUs that one sandbox can use [default: 3]
  POLVO_SANDBOX_MEMORY_GB  The most memory that one sandbox can use [default: 4]
  SANDCRAB_HOME            Sandcrab's folder, if not ~/.sandcrab
  SANDCRAB_CRABD           Sandcrab's crabd program, if not in that folder
  RUST_LOG                 What to log [default: info]

All environment variables can also be lines in the file .env of the data directory.";

#[derive(Debug, Args)]
pub struct Config {
    /// TCP port to bind on 127.0.0.1
    #[arg(long, default_value_t = 4141)]
    pub port: u16,

    /// Data directory (defaults to platform ProjectDirs for Polvo)
    #[arg(long)]
    pub data_dir: Option<PathBuf>,

    /// The address people open Polvo at, through a reverse proxy, such as https://polvo.example.com
    #[arg(long, env = "POLVO_PUBLIC_URL", value_parser = parse_public_url)]
    pub public_url: Option<Url>,

    /// The longest time in minutes that an agent on Claude Code can give one command
    #[arg(
        long,
        env = "POLVO_CLAUDE_COMMAND_LIMIT_MINUTES",
        default_value_t = DEFAULT_CLAUDE_COMMAND_LIMIT_MINUTES,
        value_parser = value_parser!(u32).range(1..=1440)
    )]
    pub claude_command_limit_minutes: u32,

    /// SubQ model for agents without a model of their own
    #[arg(long, env = "POLVO_MODEL", default_value = DEFAULT_MODEL, value_parser = NonEmptyStringValueParser::new())]
    pub model: String,

    /// Enable dev mode (allows Origin http://localhost:3000)
    #[arg(long, default_value_t = false)]
    pub dev: bool,

    /// Runtime implementation to use
    #[arg(long, value_enum, default_value_t = RuntimeKind::Live)]
    pub runtime: RuntimeKind,

    /// Do not open a browser after the server starts
    #[arg(long, default_value_t = false)]
    pub no_open: bool,

    /// Open a browser after the server starts
    #[arg(long, default_value_t = false)]
    pub open: bool,

    /// Delay in milliseconds between scripted runtime steps
    #[arg(long, env = "POLVO_SCRIPTED_DELAY_MS", default_value_t = 40)]
    pub scripted_delay_ms: u64,

    /// Register or reuse a dev space (repeatable; paired by index with --project and --readonly)
    #[arg(long = "dev-space")]
    pub dev_spaces: Vec<String>,

    /// Writable project directory for the corresponding --dev-space (repeatable)
    #[arg(long = "project")]
    pub projects: Vec<PathBuf>,

    /// Read-only directory for the corresponding --dev-space (repeatable)
    #[arg(long = "readonly")]
    pub readonlys: Vec<PathBuf>,
}

/// The settings of `polvo arm`. No `Debug`: the code is a secret.
#[derive(Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct ArmConfig {
    #[command(subcommand)]
    pub command: Option<ArmCommand>,

    /// The hub's address, such as https://polvo.example.com
    #[arg(long, requires = "code", value_parser = parse_hub_url)]
    pub hub: Option<Url>,

    /// A one-time code that the owner made on the hub. It replaces a hub joined before
    #[arg(long, requires = "hub")]
    pub code: Option<String>,

    /// What the hub calls this arm (defaults to the computer's name)
    #[arg(long, requires = "code")]
    pub name: Option<String>,

    /// Where to keep the folder polvo-arm, with the hub's address and this arm's token (defaults to
    /// the platform's folder for data)
    #[arg(long)]
    pub data_dir: Option<PathBuf>,
}

#[derive(Subcommand)]
pub enum ArmCommand {
    /// Give Git the password of the hub that this computer joined, and of no other address. Git runs
    /// it, as a credential helper
    GitCredential {
        /// What Git wants. Only `get` does something
        operation: String,

        /// The --data-dir that this computer joined with, as a full path
        #[arg(long)]
        data_dir: Option<PathBuf>,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum RuntimeKind {
    Scripted,
    Live,
}

pub fn default_data_dir() -> Result<PathBuf> {
    let dirs = ProjectDirs::from("org", "polvera", "Polvo")
        .context("could not determine platform data directory")?;
    Ok(dirs.data_dir().to_path_buf())
}

/// Not the folder of a Polvo that serves on the same computer.
pub fn default_arm_dir() -> Result<PathBuf> {
    let dirs = ProjectDirs::from("org", "polvera", "Polvo-Arm")
        .context("could not determine platform data directory")?;
    Ok(dirs.data_dir().to_path_buf())
}

/// Adds the `.env` file of the data directory to the environment. A variable that is already set
/// keeps its value. No other folder is read: agents can write in projects, and these settings name
/// programs that run on the host. Call it before the process has other threads.
pub fn load_env_file(data_dir: &Path) -> Result<()> {
    let path = data_dir.join(".env");
    match dotenvy::from_path(&path) {
        Ok(()) => Ok(()),
        Err(err) if err.not_found() => Ok(()),
        // The error holds the line, which can be a secret.
        Err(dotenvy::Error::LineParse(..)) => {
            bail!("{} has a line that is not NAME=value", path.display())
        }
        Err(err) => Err(err).with_context(|| format!("failed to read {}", path.display())),
    }
}

pub fn subq_api_key() -> Option<String> {
    let key = std::env::var("SUBQ_API_KEY").ok()?;
    Some(key).filter(|key| !key.trim().is_empty())
}

/// The most that one sandbox can use. Nothing is set aside for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SandboxLimits {
    pub cpus: u32,
    pub memory_gb: u32,
}

pub fn sandbox_limits() -> Result<SandboxLimits> {
    let limit = |name, default| limit(name, std::env::var_os(name), default);
    Ok(SandboxLimits {
        cpus: limit("POLVO_SANDBOX_CPUS", 3)?,
        memory_gb: limit("POLVO_SANDBOX_MEMORY_GB", 4)?,
    })
}

fn limit(name: &str, value: Option<OsString>, default: u32) -> Result<u32> {
    let Some(value) = value else {
        return Ok(default);
    };
    let number = value.to_str().and_then(|text| text.trim().parse().ok());
    number
        .filter(|number| (1..=256).contains(number))
        .with_context(|| format!("{name} must be a whole number from 1 to 256"))
}

pub fn sandcrab_home() -> Option<PathBuf> {
    set_path(std::env::var_os("SANDCRAB_HOME"))
}

pub fn sandcrab_crabd() -> Option<PathBuf> {
    set_path(std::env::var_os("SANDCRAB_CRABD"))
}

/// An empty variable counts as not set, as in Sandcrab.
fn set_path(value: Option<OsString>) -> Option<PathBuf> {
    value.filter(|value| !value.is_empty()).map(PathBuf::from)
}

/// For tests: a command that takes the place of Claude Code and Antigravity, without a sandbox.
pub fn acp_command() -> Option<Vec<String>> {
    let command = std::env::var("POLVO_ACP_COMMAND").ok()?;
    let argv: Vec<String> = command.split_whitespace().map(str::to_owned).collect();
    Some(argv).filter(|argv| !argv.is_empty())
}

/// For tests: a program that stands in for the sandboxes of Polvo's own jobs. It gets a
/// `<guest>=<host>` for each folder, then `--` and what to run.
pub fn sandbox_command() -> Option<OsString> {
    std::env::var_os("POLVO_SANDBOX_COMMAND")
}

/// Checks the value of `--public-url`: http or https, with a host and nothing after it.
pub fn parse_public_url(text: &str) -> Result<Url, String> {
    let url = Url::parse(text).map_err(|err| err.to_string())?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err("use an http or https address, such as https://polvo.example.com".into());
    }
    if url.path() != "/" || url.query().is_some() || !url.username().is_empty() {
        return Err("give the address without a path, such as https://polvo.example.com".into());
    }
    Ok(url)
}

/// The address of a hub. A code and a token go there, so plain http stays on this computer.
pub fn parse_hub_url(text: &str) -> Result<Url, String> {
    let url = parse_public_url(text)?;
    if url.scheme() != "https" && !is_loopback(&url) {
        return Err(
            "use https://, because http:// sends the code and the token over the network, where others can read them"
                .into(),
        );
    }
    Ok(url)
}

/// True when the address is on this computer. No name but `localhost` counts.
pub fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        Some(Host::Domain(name)) => name == "localhost",
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hub_has_https_unless_it_is_on_this_computer() {
        for safe in [
            "https://polvo.example.com",
            "https://192.168.1.5",
            "http://127.0.0.1:4141",
            "http://127.8.9.1",
            "http://[::1]:4141",
            "http://localhost:4141",
            "http://LOCALHOST",
        ] {
            assert!(parse_hub_url(safe).is_ok(), "{safe}");
        }
        for open in [
            "http://polvo.example.com",
            "http://192.168.1.5",
            "http://0.0.0.0:4141",
            "http://[::2]",
            "http://localhost.example.com",
            "http://127.0.0.1.example.com",
            "http://notlocalhost",
        ] {
            let refused = parse_hub_url(open).unwrap_err();
            assert!(refused.contains("https://"), "{open}: {refused}");
        }
    }

    #[test]
    fn public_url_is_an_address_without_a_path() {
        assert!(parse_public_url("https://polvo.example.com").is_ok());
        assert!(parse_public_url("http://10.0.0.2:8080/").is_ok());
        assert!(parse_public_url("https://polvo.example.com/app").is_err());
        assert!(parse_public_url("ftp://polvo.example.com").is_err());
        assert!(parse_public_url("polvo.example.com").is_err());
    }

    #[test]
    fn a_sandbox_limit_is_a_whole_number_above_zero() {
        let read = |value: Option<&str>| limit("LIMIT", value.map(OsString::from), 3);
        assert_eq!(read(None).unwrap(), 3);
        assert_eq!(read(Some("14")).unwrap(), 14);
        for wrong in ["", "0", "-1", "2.5", "all", "257"] {
            let error = read(Some(wrong)).unwrap_err().to_string();
            assert!(error.starts_with("LIMIT must be"), "{wrong}: {error}");
        }
    }

    #[test]
    fn an_empty_variable_names_no_path() {
        let read = |value: Option<&str>| set_path(value.map(OsString::from));
        assert_eq!(read(None), None);
        assert_eq!(read(Some("")), None);
        assert_eq!(read(Some("/opt/crab")), Some("/opt/crab".into()));
    }

    #[test]
    fn a_broken_line_in_the_env_file_is_reported_without_its_text() {
        let data = tempfile::TempDir::new().unwrap();
        load_env_file(data.path()).unwrap();
        std::fs::write(data.path().join(".env"), "my secret key\n").unwrap();
        let error = format!("{:?}", load_env_file(data.path()).unwrap_err());
        assert!(error.contains(".env has a line"), "{error}");
        assert!(!error.contains("secret"), "{error}");
    }
}
