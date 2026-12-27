//! The workbenches of the spaces: named sandboxes on an arm. The arm's Sandcrab is the only list
//! of them, and labels say whose each one is.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use sandcrab_sdk::protocol::api::{NetworkMode, Resources, SandboxCreate, SandboxListParams};
use tokio::sync::OwnedMutexGuard;

use super::connected::ConnectedArms;
use super::sandcrab::{MAX_CPUS, MAX_MEMORY_MB};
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

/// One workbench of a space on an arm.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WorkbenchId {
    pub arm: ArmId,
    /// From the turn, never from what an agent typed.
    pub space: SpaceId,
    pub name: WorkbenchName,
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
    /// Finds the workbench, or makes a new and empty one. Once it has started, it goes on when the
    /// caller stops waiting, and whoever opens the same name next waits for it.
    pub async fn open_workbench(&self, id: WorkbenchId, agent: &AgentId) -> Result<Opened> {
        let (arms, agent) = (self.clone(), agent.clone());
        // Outside the task: a caller that stops waiting for its turn makes nothing later.
        let turn = self.at_work.take(&id).await;
        let opening = tokio::spawn(async move {
            let _turn = turn;
            let labels = labels(&id.space, Some(&id.name));
            if !arms.sandboxes(&id.arm, &labels).await?.is_empty() {
                return Ok(Opened::Existing);
            }
            let workbench = new_workbench(labels, &agent);
            arms.ask_sandcrab_for(CREATE_WAIT, &id.arm, async |client| {
                client.create(&workbench).await
            })
            .await?;
            Ok(Opened::New)
        });
        opening.await.context("opening the workbench failed")?
    }

    /// Removes the workbench with its files. False when there is none. It goes on when the caller
    /// stops waiting.
    pub async fn remove_workbench(&self, id: WorkbenchId) -> Result<bool> {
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
            Ok(!found.is_empty())
        });
        removing.await.context("removing the workbench failed")?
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

    /// The ids of the sandboxes on an arm that carry these labels, each with all its labels.
    async fn sandboxes(
        &self,
        arm: &ArmId,
        labels: &BTreeMap<String, String>,
    ) -> Result<Vec<(String, BTreeMap<String, String>)>> {
        let wanted = SandboxListParams {
            labels: labels.clone(),
            ..Default::default()
        };
        let listed = self
            .ask_sandcrab_for(CALL_WAIT, arm, async |client| client.list(&wanted).await)
            .await?;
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
