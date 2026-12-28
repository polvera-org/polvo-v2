//! The workbenches of the spaces: named sandboxes on an arm. The arm's Sandcrab is the only list
//! of them, and labels say whose each one is.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use sandcrab_sdk::protocol::api::{NetworkMode, Resources, SandboxCreate, SandboxListParams};
use sandcrab_sdk::server_client::ServerClient;
use tokio::sync::OwnedMutexGuard;

use super::connected::ConnectedArms;
use super::sandcrab::{MAX_CPUS, MAX_MEMORY_MB};
use super::ssh::NO_HOST;
use super::ssh_folder::SshFolder;
use super::streams::CALL_WAIT;
use crate::sandbox::SANDBOX_TEMPLATE;
use crate::types::{AgentId, ArmId, SpaceId, WorkbenchName};

const SPACE_LABEL: &str = "polvo.space";
const NAME_LABEL: &str = "polvo.workbench";
const OPENED_BY_LABEL: &str = "polvo.opened-by";
/// The hub reads no more than these of what an arm lists.
const MAX_LISTED: usize = 64;
/// How long the hub waits for a new workbench. An agent's tool gives up long before, and the name
/// stays taken: the arm lists a sandbox only when it is ready, so another open would make a second.
/// That still happens when the hub stops waiting and the arm goes on: after a create that takes
/// longer than this, a connection that broke, or a restart of the hub.
const CREATE_WAIT: Duration = Duration::from_secs(600);
/// Sandcrab 0.5.5 was the first to put an SSH server in the image.
const OLD_IMAGE: &str = "The image of the sandboxes on this arm is too old: it has no SSH server, \
    so a workbench there cannot be used, and none was opened. Only the owner can change that, on \
    the arm: install Sandcrab again (`curl -fsSL \
    https://raw.githubusercontent.com/polvera-org/sandcrab/main/scripts/install.sh | sh`), build \
    the image (`~/.sandcrab/dist/current/templates/build.sh base ts-dev general`), and start the \
    arm again. On a Mac, Docker must be running for the build and for the next workbench. Until then \
    another try ends the same way.";

/// One workbench of a space on an arm.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WorkbenchId {
    pub arm: ArmId,
    /// From the turn, never from what an agent typed.
    pub space: SpaceId,
    pub name: WorkbenchName,
}

impl WorkbenchId {
    /// What `ssh` calls the workbench. It has the arm's id, since two arms can have one name.
    pub fn host(&self) -> String {
        format!("{}.{}.arm", self.name, self.arm)
    }

    /// The workbench of this space that a host names.
    pub(super) fn of_host(host: &str, space: &SpaceId) -> Result<Self> {
        let parts = host
            .strip_suffix(".arm")
            .and_then(|host| host.split_once('.'));
        let named = parts.and_then(|(name, arm)| Some((name.parse().ok()?, ArmId::from(arm))));
        let (name, arm) = named.context(NO_HOST)?;
        Ok(Self {
            arm,
            space: space.clone(),
            name,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opened {
    New,
    Existing,
}

/// The workbenches that are being opened or removed, each by one caller at a time.
#[derive(Default)]
pub(super) struct AtWork(Mutex<HashMap<WorkbenchId, Arc<tokio::sync::Mutex<()>>>>);

impl AtWork {
    async fn take(&self, id: &WorkbenchId) -> OwnedMutexGuard<()> {
        let turn = {
            let mut names = self.0.lock().expect("workbenches mutex poisoned");
            names.retain(|_, turn| Arc::strong_count(turn) > 1);
            names.entry(id.clone()).or_default().clone()
        };
        turn.lock_owned().await
    }
}

impl ConnectedArms {
    /// Finds the workbench, or makes a new and empty one, and lets `ssh` of the sandboxes with this
    /// `home` into it. Once it has started, it goes on when the caller stops waiting, and whoever
    /// opens the same name next waits for it.
    pub async fn open_workbench(
        &self,
        id: WorkbenchId,
        agent: &AgentId,
        home: PathBuf,
    ) -> Result<Opened> {
        let (arms, agent) = (self.clone(), agent.clone());
        // Outside the task: a caller that stops waiting for its turn makes nothing later.
        let turn = self.at_work.take(&id).await;
        let opening = tokio::spawn(async move {
            let _turn = turn;
            let (sandbox, opened) = match arms.workbench(&id).await? {
                Some(sandbox) => (sandbox, Opened::Existing),
                None => {
                    let workbench = new_workbench(labels(&id.space, Some(&id.name)), &agent);
                    let create = async |client: ServerClient| client.create(&workbench).await;
                    let made = arms.ask_sandcrab_for(CREATE_WAIT, &id.arm, create).await?;
                    SshFolder::open(&home)?.forget(&id.host())?;
                    (made.sandbox_id, Opened::New)
                }
            };
            if !arms.let_in(&id, &sandbox, &home).await? {
                // Nobody was ever in this one, so it has no files. Another of the same name may have
                // some. If this fails, the next open finds it and tries again.
                let destroy = async |client: ServerClient| client.destroy(&sandbox).await;
                let _ = arms.ask_sandcrab(&id.arm, destroy).await;
                SshFolder::open(&home)?.forget(&id.host())?;
                bail!(OLD_IMAGE);
            }
            Ok(opened)
        });
        opening.await.context("opening the workbench failed")?
    }

    /// Removes the workbench with its files, and its keys from `home`. False when there is none. It
    /// goes on when the caller stops waiting.
    pub async fn remove_workbench(&self, id: WorkbenchId, home: PathBuf) -> Result<bool> {
        let arms = self.clone();
        let removing = tokio::spawn(async move {
            let _turn = arms.at_work.take(&id).await;
            let labels = labels(&id.space, Some(&id.name));
            let found = arms.sandboxes(&id.arm, &labels).await?;
            // More than one only as `CREATE_WAIT` says.
            for (sandbox, _) in &found {
                arms.ask_sandcrab(&id.arm, async |client| client.destroy(sandbox).await)
                    .await?;
            }
            SshFolder::open(&home)?.forget(&id.host())?;
            Ok(!found.is_empty())
        });
        removing.await.context("removing the workbench failed")?
    }

    /// The sandbox that is this workbench. Of more than one it is always the oldest, so that every
    /// open and every `ssh` reach the same files.
    pub(super) async fn workbench(&self, id: &WorkbenchId) -> Result<Option<String>> {
        let labels = labels(&id.space, Some(&id.name));
        let found = self.sandboxes(&id.arm, &labels).await?;
        Ok(found.into_iter().next().map(|(sandbox, _)| sandbox))
    }

    /// The names of the workbenches that a space has on an arm.
    pub async fn workbenches(&self, arm: &ArmId, space: &SpaceId) -> Result<Vec<WorkbenchName>> {
        let found = self.sandboxes(arm, &labels(space, None)).await?;
        // A label with another text is none of the hub's, and no agent reads it.
        let mut names: Vec<WorkbenchName> = found
            .iter()
            .filter_map(|(_, labels)| labels.get(NAME_LABEL)?.parse().ok())
            .collect();
        names.sort();
        names.dedup();
        Ok(names)
    }

    /// The ids of the sandboxes on an arm that carry these labels, each with all its labels, the
    /// oldest first.
    async fn sandboxes(
        &self,
        arm: &ArmId,
        labels: &BTreeMap<String, String>,
    ) -> Result<Vec<(String, BTreeMap<String, String>)>> {
        let wanted = SandboxListParams {
            labels: labels.clone(),
            ..Default::default()
        };
        let mut listed = self
            .ask_sandcrab_for(CALL_WAIT, arm, async |client| client.list(&wanted).await)
            .await?;
        listed.sort_by(|a, b| (&a.created_at, &a.sandbox_id).cmp(&(&b.created_at, &b.sandbox_id)));
        // The arm was asked for these only, but the hub does not take its word for it.
        let carries = |has: &BTreeMap<String, String>| {
            let mut labels = labels.iter();
            labels.all(|(key, value)| has.get(key) == Some(value))
        };
        Ok(listed
            .into_iter()
            .filter(|sandbox| carries(&sandbox.labels))
            .map(|sandbox| (sandbox.sandbox_id, sandbox.labels))
            .take(MAX_LISTED)
            .collect())
    }
}

fn labels(space: &SpaceId, name: Option<&WorkbenchName>) -> BTreeMap<String, String> {
    let space = (SPACE_LABEL.to_string(), space.to_string());
    let name = name.map(|name| (NAME_LABEL.to_string(), name.to_string()));
    [space].into_iter().chain(name).collect()
}

/// All that a workbench is made with. Nothing of it comes from what an agent typed but the name.
fn new_workbench(mut labels: BTreeMap<String, String>, agent: &AgentId) -> SandboxCreate {
    labels.insert(OPENED_BY_LABEL.to_string(), agent.to_string());
    SandboxCreate {
        labels,
        user: Some("1000:1000".to_string()),
        network: NetworkMode::Unrestricted,
        // No time limit. Without this line Sandcrab would set its own.
        ttl_secs: Some(None),
        resources: Resources {
            vcpu: Some(MAX_CPUS),
            memory_mb: Some(MAX_MEMORY_MB),
            // Docker does not hold a sandbox to it.
            disk_mb: Some(32 * 1024),
            ..Default::default()
        },
        // Builds run what they put in `/tmp`, as in a turn's own sandbox.
        tmp_exec: true,
        ..SandboxCreate::new(SANDBOX_TEMPLATE)
    }
}
