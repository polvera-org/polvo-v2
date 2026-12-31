//! How an arm puts a newer Polvo in its own place, when its hub says that the owner wants that.
//!
//! The hub names only its version. The installer below, and in it the address of the releases, is
//! part of this program. It installs into a folder of its own beside the running program, which is
//! then replaced by a rename: macOS kills a program whose file was written over. The arm's service
//! starts the new one. It is on trial until the hub answers it, and else puts the old one back.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use std::{env, fmt, fs};

use anyhow::{Context, Error, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use tokio::process::Command;
use tokio::time::{sleep, timeout};

use super::join::printable;
use crate::auth::write_secret_file;
use crate::types::{ArmUpdateState, ArmUpdateStep};

const INSTALLER: &str = include_str!("../../../../install.sh");
/// What the installer exits with when the release has no package for this system, or not yet.
const NO_PACKAGE: i32 = 3;
/// What the files of the arm's service set, and nothing else.
const SERVICE_VARIABLE: &str = "POLVO_ARM_SERVICE";
const TRIAL_FILE: &str = "update.json";
/// How long the hub may take to answer a new version.
const TRIAL: Duration = Duration::from_secs(5 * 60);
/// A version that ends before that gets this many starts.
const TRIAL_STARTS: u32 = 3;
/// Long enough for a slow line. The installer itself gives up on a download that stands still.
const INSTALL_WAIT: Duration = Duration::from_secs(30 * 60);
const FIRST_RUN_WAIT: Duration = Duration::from_secs(30);

/// The version of a release: three numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Release([u64; 3]);

impl Release {
    /// Nothing for any text that is not written exactly as a release is.
    pub fn parse(text: &str) -> Option<Self> {
        let numbers: Vec<u64> = text
            .split('.')
            .map(|part| part.parse().ok())
            .collect::<Option<_>>()?;
        let release = Self(numbers.try_into().ok()?);
        (release.to_string() == text).then_some(release)
    }
}

impl fmt::Display for Release {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [major, minor, patch] = self.0;
        write!(f, "{major}.{minor}.{patch}")
    }
}

/// How an arm writes a step in `UPDATE_HEADER`: the state and, after a space, the sentence.
pub(super) fn step_as_said(step: &ArmUpdateStep) -> String {
    match &step.message {
        Some(message) => format!("{} {message}", step.state.as_str()),
        None => step.state.as_str().to_string(),
    }
}

/// The text is another computer's: it is bounded and cleaned. Only the owner can ask.
pub(super) fn step_said(said: &[u8]) -> Option<ArmUpdateStep> {
    let said = printable(&String::from_utf8_lossy(said));
    let (state, message) = said.split_once(' ').unwrap_or((&said, ""));
    let state = state.parse().ok()?;
    (state != ArmUpdateState::Asked).then(|| ArmUpdateStep {
        state,
        message: (!message.is_empty()).then(|| message.to_string()),
    })
}

/// Why there is no new program in the place of this one.
pub(super) enum NotInstalled {
    NoPackageYet,
    Failed(Error),
}

impl<E: Into<Error>> From<E> for NotInstalled {
    fn from(why: E) -> Self {
        Self::Failed(why.into())
    }
}

/// The new version on trial, on disk from just before the exchange until a hub answers.
#[derive(Serialize, Deserialize)]
struct Trial {
    version: String,
    starts: u32,
}

/// The program of this arm, and the one that it can put in its place.
pub(super) struct SelfUpdate {
    /// Empty when the system does not say where the program is.
    program: PathBuf,
    version: String,
    trial_file: PathBuf,
    has_service: bool,
    on_trial: AtomicBool,
    /// Of this version, while it is on trial.
    starts: u32,
    /// The version that was tried before this one came back.
    given_up: Option<String>,
}

impl SelfUpdate {
    /// Call it once, when the arm starts: it counts the starts of a trial.
    pub fn at_start(folder: &Path, version: &str) -> Self {
        let program = env::current_exe().and_then(fs::canonicalize);
        let has_service = env::var_os(SERVICE_VARIABLE).is_some();
        Self::of(program.unwrap_or_default(), folder, version, has_service)
    }

    fn of(program: PathBuf, folder: &Path, version: &str, has_service: bool) -> Self {
        let mut update = Self {
            program,
            version: version.to_string(),
            trial_file: folder.join(TRIAL_FILE),
            has_service,
            on_trial: AtomicBool::new(false),
            starts: 0,
            given_up: None,
        };
        let trial = fs::read_to_string(&update.trial_file).ok();
        let Some(mut trial) = trial.and_then(|text| serde_json::from_str::<Trial>(&text).ok())
        else {
            return update;
        };
        if trial.version == version {
            trial.starts += 1;
            if let Err(why) = update.save(&trial) {
                eprintln!("This start of the new version was not counted: {why:#}");
            }
            update.on_trial = AtomicBool::new(true);
            update.starts = trial.starts;
        } else if !update.old_program().exists() {
            // Going back is a rename, so the kept program is gone. Is it there, then the arm was
            // stopped before the exchange.
            update.given_up = Some(trial.version);
        }
        update
    }

    fn save(&self, trial: &Trial) -> Result<()> {
        write_secret_file(&self.trial_file, &serde_json::to_string(trial)?)
    }

    fn old_program(&self) -> PathBuf {
        let mut path = self.program.clone().into_os_string();
        path.push(".old");
        path.into()
    }

    /// What this arm tells its hub first.
    pub fn first_step(&self) -> ArmUpdateStep {
        match &self.given_up {
            Some(tried) => failed(format!(
                "Polvo {tried} was installed and got no answer from the hub, so this computer went \
                 back to Polvo {}.",
                self.version
            )),
            None => ArmUpdateState::Ready.into(),
        }
    }

    /// The hub took or refused this version, so the version works, and the hub knows of a trial.
    pub fn answered(&self) {
        self.on_trial.store(false, Ordering::Relaxed);
        if self.trial_file.exists()
            && let Err(why) = fs::remove_file(&self.trial_file)
        {
            eprintln!("Cannot remove {}: {why}", self.trial_file.display());
        }
    }

    /// Whether this version ended again and again before the hub answered it.
    pub fn starts_too_often(&self) -> bool {
        self.starts > TRIAL_STARTS
    }

    /// Puts the old program back if this one is on trial. True: the arm must start again.
    pub fn goes_back(&self) -> bool {
        if !self.on_trial.load(Ordering::Relaxed) {
            return false;
        }
        match fs::rename(self.old_program(), &self.program) {
            Ok(()) => {
                println!("The hub did not answer this version. The arm goes back to the old one.");
                true
            }
            Err(why) => {
                eprintln!("The arm cannot go back to its old version: {why}");
                false
            }
        }
    }

    /// Ends when the trial took too long and the old program is back in its place.
    pub async fn gone_back(&self) {
        sleep(TRIAL).await;
        if !self.goes_back() {
            std::future::pending().await
        }
    }

    /// Puts the release that the hub named in the place of this program.
    pub async fn install(&self, named: &str) -> Result<(), NotInstalled> {
        let wanted = Release::parse(named).context("The hub named no release of Polvo.")?;
        if Release::parse(&self.version).is_none_or(|own| wanted <= own) {
            return Err(anyhow!(
                "The hub asked for Polvo {wanted}, which is not newer than Polvo {} on this \
                 computer.",
                self.version
            )
            .into());
        }
        if !self.has_service {
            return Err(anyhow!(
                "This arm cannot update itself: it was not started by its service, or an older \
                 Polvo installed the service. On that computer, run the installer with \
                 POLVO_INSTALL_ARM_SERVICE=1 and start the arm again."
            )
            .into());
        }
        let folder = self
            .program
            .parent()
            .context("The arm does not find its own program.")?
            .join(".polvo-update");
        let installed = self.install_through(&folder, wanted).await;
        let _ = fs::remove_dir_all(&folder);
        installed
    }

    /// `folder` is on the disk of the program, so that a rename can move the new one.
    async fn install_through(&self, folder: &Path, wanted: Release) -> Result<(), NotInstalled> {
        // An arm that was stopped here before has left it.
        let _ = fs::remove_dir_all(folder);
        fs::create_dir(folder).with_context(|| format!("cannot write {}", folder.display()))?;
        let mut installer = Command::new("sh");
        installer
            .args(["-c", INSTALLER, "polvo-install"])
            .env("POLVO_VERSION", wanted.to_string())
            .env("PREFIX", folder)
            .env("TMPDIR", folder)
            // It installs no service and asks nothing.
            .env("POLVO_NONINTERACTIVE", "1");
        for other in [
            "POLVO_REPO",
            "POLVO_TARBALL",
            "POLVO_BIN",
            "POLVO_INSTALL_SERVICE",
            "POLVO_INSTALL_ARM_SERVICE",
        ] {
            installer.env_remove(other);
        }
        let ended = output(&mut installer, INSTALL_WAIT).await;
        let ended = ended.context("the installer did not end")?;
        if ended.status.code() == Some(NO_PACKAGE) {
            return Err(NotInstalled::NoPackageYet);
        }
        if !ended.status.success() {
            let said = String::from_utf8_lossy(&ended.stderr);
            let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
            return Err(anyhow!("the installer said: {said}").into());
        }

        let new = folder.join("bin").join("polvo");
        let ended = output(Command::new(&new).arg("--version"), FIRST_RUN_WAIT).await;
        let ended = ended.context("the new version does not start on this computer")?;
        let said = String::from_utf8_lossy(&ended.stdout);
        if !ended.status.success() || said.trim() != format!("polvo {wanted}") {
            return Err(anyhow!(
                "the new version does not start on this computer ({}): {} {}",
                ended.status,
                said.trim(),
                String::from_utf8_lossy(&ended.stderr).trim()
            )
            .into());
        }
        Ok(self.exchange(&new, wanted)?)
    }

    /// At every moment there is a whole program in the place that the service starts.
    fn exchange(&self, new: &Path, wanted: Release) -> Result<()> {
        // Or a power cut could leave an empty file under the name.
        fs::File::open(new)?.sync_all()?;
        let old = self.old_program();
        if old.exists() {
            fs::remove_file(&old).context("cannot remove the version kept before")?;
        }
        fs::hard_link(&self.program, &old).context("cannot keep the old version")?;
        self.save(&Trial {
            version: wanted.to_string(),
            starts: 0,
        })?;
        fs::rename(new, &self.program).context("cannot put the new version in its place")
    }
}

pub(super) fn failed(why: String) -> ArmUpdateStep {
    ArmUpdateStep {
        state: ArmUpdateState::Failed,
        message: Some(printable(&why)),
    }
}

async fn output(command: &mut Command, wait: Duration) -> Result<std::process::Output> {
    let output = command.stdin(Stdio::null()).kill_on_drop(true).output();
    match timeout(wait, output).await {
        Ok(output) => Ok(output?),
        Err(_) => bail!("it took longer than {} seconds", wait.as_secs()),
    }
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn only_the_exact_text_of_a_release_is_one() {
        for text in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "v1.2.3",
            "1.2.3-rc1",
            "+1.2.3",
            "01.2.3",
            "1.2.3 ",
            "1.2.3\n",
            "1.2.$(id)",
            "../../1.2.3",
            "1.2.99999999999999999999",
        ] {
            assert_eq!(Release::parse(text), None, "{text:?}");
        }
        let release = |text| Release::parse(text).unwrap();
        assert!(release("0.10.0") > release("0.9.9"));
        assert_eq!(release("0.2.8").to_string(), "0.2.8");
    }

    #[test]
    fn an_arm_cannot_say_that_the_owner_asked() {
        let said = |text: &str| step_said(text.as_bytes());
        assert_eq!(said("asked"), None);
        assert_eq!(said("no state"), None);
        assert_eq!(said("ready"), Some(ArmUpdateState::Ready.into()));
        let full = failed("The disk\n is full.".to_string());
        assert_eq!(full.message.as_deref(), Some("The disk is full."));
        assert_eq!(said(&step_as_said(&full)), Some(full));
    }

    /// A new version just after the exchange, started, and what was there before it.
    fn on_trial(folder: &TempDir) -> SelfUpdate {
        let program = folder.path().join("polvo");
        fs::write(&program, "old").unwrap();
        let new = folder.path().join("new");
        fs::write(&new, "new").unwrap();
        let old = SelfUpdate::of(program.clone(), folder.path(), "1.0.0", true);
        assert_eq!(old.first_step(), ArmUpdateState::Ready.into());
        old.exchange(&new, Release([1, 1, 0])).unwrap();
        assert_eq!(fs::read_to_string(&program).unwrap(), "new");
        SelfUpdate::of(program, folder.path(), "1.1.0", true)
    }

    #[tokio::test(start_paused = true)]
    async fn a_version_without_an_answer_goes_back_once_after_five_minutes() {
        let folder = TempDir::new().unwrap();
        let new = on_trial(&folder);
        let program = new.program.clone();
        let early = timeout(TRIAL - Duration::from_secs(1), new.gone_back()).await;
        assert!(early.is_err());
        assert_eq!(fs::read_to_string(&program).unwrap(), "new");
        new.gone_back().await;
        assert_eq!(fs::read_to_string(&program).unwrap(), "old");

        let old = SelfUpdate::of(program, folder.path(), "1.0.0", true);
        assert_eq!(old.first_step().state, ArmUpdateState::Failed);
        // The old version is not on trial itself.
        assert!(timeout(TRIAL * 10, old.gone_back()).await.is_err());
        // Said once.
        old.answered();
        let again = SelfUpdate::of(old.program, folder.path(), "1.0.0", true);
        assert_eq!(again.first_step(), ArmUpdateState::Ready.into());
    }

    #[tokio::test(start_paused = true)]
    async fn a_version_that_the_hub_answered_stays() {
        let folder = TempDir::new().unwrap();
        let new = on_trial(&folder);
        new.answered();
        assert!(timeout(TRIAL * 10, new.gone_back()).await.is_err());
        let again = SelfUpdate::of(new.program, folder.path(), "1.1.0", true);
        assert!(!again.goes_back());
        assert_eq!(fs::read_to_string(&again.program).unwrap(), "new");
        // The old one is kept.
        assert_eq!(fs::read_to_string(again.old_program()).unwrap(), "old");
    }

    #[test]
    fn an_arm_stopped_before_the_exchange_has_not_gone_back() {
        let folder = TempDir::new().unwrap();
        let new = on_trial(&folder);
        // As if the rename had not happened: the old program runs, and the kept one is there.
        let old = SelfUpdate::of(new.program, folder.path(), "1.0.0", true);
        assert_eq!(old.first_step(), ArmUpdateState::Ready.into());
        assert!(!old.goes_back());
    }
}
