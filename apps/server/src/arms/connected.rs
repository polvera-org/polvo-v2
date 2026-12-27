use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use anyhow::Result;
use axum::extract::ws::{CloseFrame, Message, WebSocket};
use tokio::sync::mpsc;
use tokio::sync::oneshot::{Receiver, Sender, channel};
use tokio::time::{Instant, timeout, timeout_at};

use super::join::printable;
use super::streams::{StreamId, Streams};
use super::workbenches::AtWork;
use super::{GOODBYE_WAIT, PING_EVERY, REMOVED, REPLACED, SILENCE, VERSION, WORKBENCHES_READY};
use crate::storage::Storage;
use crate::types::{Arm, ArmId, ArmState, ArmUpdate, ArmWorkbenches};

/// Why the hub ends the connection of an arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goodbye {
    Removed,
    Replaced,
}

impl Goodbye {
    fn frame(self) -> CloseFrame {
        let (code, reason) = match self {
            Self::Removed => (REMOVED, "The hub removed this arm."),
            Self::Replaced => (
                REPLACED,
                "This arm joined or connected again, and that took its place.",
            ),
        };
        CloseFrame {
            code,
            reason: reason.into(),
        }
    }
}

/// The connection that an arm holds. Its streams end when this is dropped.
pub(super) struct Connection {
    goodbye: Sender<Goodbye>,
    pub streams: Streams,
    workbenches: Option<ArmWorkbenches>,
}

/// The arms that are connected now. An arm is online while it is here.
#[derive(Clone)]
pub struct ConnectedArms {
    pub(super) storage: Storage,
    /// Who takes an arm out for a `Goodbye` also sends it.
    open: Arc<Mutex<HashMap<ArmId, Connection>>>,
    /// The arms that were refused for their version, each with the one it named, if it named one.
    outdated: Arc<Mutex<HashMap<ArmId, Option<String>>>>,
    pub(super) at_work: Arc<AtWork>,
}

/// What a connection waits for: why it ends, and the streams that the hub asks for.
type Entered = (Receiver<Goodbye>, mpsc::Receiver<StreamId>);

impl ConnectedArms {
    pub fn new(storage: Storage) -> Self {
        Self {
            storage,
            open: Arc::default(),
            outdated: Arc::default(),
            at_work: Arc::default(),
        }
    }

    /// Every arm of the hub, the oldest first.
    pub fn list(&self) -> Result<Vec<Arm>> {
        let mut arms = self.storage.arms()?;
        let open = self.open();
        let outdated = self.outdated();
        for arm in &mut arms {
            if let Some(connection) = open.get(&arm.id) {
                arm.state = ArmState::Online;
                arm.workbenches.clone_from(&connection.workbenches);
            } else if let Some(version) = outdated.get(&arm.id) {
                arm.state = ArmState::NeedsUpdate;
                arm.update = Some(ArmUpdate {
                    arm_version: version.clone(),
                    hub_version: VERSION.to_string(),
                });
            }
        }
        Ok(arms)
    }

    /// Whether the hub takes an arm that names this version. One it refuses is listed as
    /// `needs_update` until it connects with the right one.
    pub fn takes(&self, arm: &ArmId, version: Option<&str>) -> bool {
        // The whole rule for which versions fit: the same one exactly.
        if version == Some(VERSION) {
            return true;
        }
        let version = version.map(str::to_string);
        let before = self.outdated().insert(arm.clone(), version.clone());
        // It asks again and again, which is news only the first time.
        if before != Some(version) {
            self.changed();
        }
        false
    }

    /// Ends the connection of an arm, if it has one, and forgets that it was refused.
    pub fn end(&self, arm: &ArmId, why: Goodbye) {
        self.outdated().remove(arm);
        if let Some(connection) = self.open().remove(arm) {
            let _ = connection.goodbye.send(why);
        }
    }

    /// Tells the open pages of every space to load the arms again.
    pub fn changed(&self) {
        self.storage.event_streams.publish_to_all("arms.changed");
    }

    /// Keeps an arm online until its connection ends. All that counts is that something arrives:
    /// nothing the arm sends is read. The hub sends only the names of the streams that it asks for.
    /// `workbenches` is what the arm said of them as it connected.
    pub async fn hold(
        &self,
        mut socket: WebSocket,
        arm: ArmId,
        token_hash: &str,
        workbenches: Option<&[u8]>,
    ) {
        let said = workbenches.and_then(said_of_workbenches);
        let (mut goodbye, mut asked) = match self.enter(&arm, token_hash, said) {
            Ok(Ok(entered)) => entered,
            Ok(Err(why)) => return say_goodbye(socket, why).await,
            Err(err) => {
                tracing::warn!(arm_id = %arm, error = %format!("{err:#}"), "failed to check the token of an arm");
                return;
            }
        };
        self.save_seen(&arm);
        let mut saved = Instant::now();
        let mut heard = saved;
        self.changed();
        loop {
            tokio::select! {
                why = &mut goodbye => {
                    if let Ok(why) = why {
                        say_goodbye(socket, why).await;
                    }
                    return;
                }
                Some(stream) = asked.recv() => {
                    let told = socket.send(Message::text(stream.to_string()));
                    if !matches!(timeout(GOODBYE_WAIT, told).await, Ok(Ok(()))) {
                        break;
                    }
                }
                message = timeout_at(heard + SILENCE, socket.recv()) => {
                    let Ok(Some(Ok(_))) = message else { break };
                    heard = Instant::now();
                    // An arm that sends too much does not keep the database busy.
                    if saved.elapsed() >= PING_EVERY / 2 {
                        self.save_seen(&arm);
                        saved = Instant::now();
                    }
                }
            }
        }
        if self.leave(&arm, goodbye) {
            self.changed();
        }
    }

    /// A connection that the arm still has open is replaced: the arm knows better if it is gone.
    ///
    /// The token was checked before there was a connection, and may have ended since. Who ends one
    /// calls `end` afterwards, so under the lock either this check sees it or `end` finds the arm.
    fn enter(
        &self,
        arm: &ArmId,
        token_hash: &str,
        workbenches: Option<ArmWorkbenches>,
    ) -> Result<Result<Entered, Goodbye>> {
        let (sender, goodbye) = channel();
        let (streams, asked) = Streams::new();
        let mut open = self.open();
        match self.storage.arm_token_hash(arm)? {
            None => return Ok(Err(Goodbye::Removed)),
            Some(known) if known != token_hash => return Ok(Err(Goodbye::Replaced)),
            Some(_) => {}
        }
        let connection = Connection {
            goodbye: sender,
            streams,
            workbenches,
        };
        if let Some(old) = open.insert(arm.clone(), connection) {
            let _ = old.goodbye.send(Goodbye::Replaced);
        }
        self.outdated().remove(arm);
        Ok(Ok((goodbye, asked)))
    }

    /// False when the arm was taken out already, and perhaps has another connection by now.
    fn leave(&self, arm: &ArmId, mut goodbye: Receiver<Goodbye>) -> bool {
        let mut open = self.open();
        let still_here = goodbye.try_recv().is_err();
        if still_here {
            open.remove(arm);
        }
        still_here
    }

    fn save_seen(&self, arm: &ArmId) {
        if let Err(err) = self.storage.save_arm_seen(arm) {
            tracing::warn!(arm_id = %arm, error = %format!("{err:#}"), "failed to save when an arm was last seen");
        }
    }

    pub(super) fn open(&self) -> MutexGuard<'_, HashMap<ArmId, Connection>> {
        self.open.lock().expect("connected arms mutex poisoned")
    }

    /// Taken after `open` where both are held.
    fn outdated(&self) -> MutexGuard<'_, HashMap<ArmId, Option<String>>> {
        self.outdated.lock().expect("outdated arms mutex poisoned")
    }
}

/// The text is another computer's: it is bounded and cleaned as the arm does with the hub's.
fn said_of_workbenches(said: &[u8]) -> Option<ArmWorkbenches> {
    let said = printable(&String::from_utf8_lossy(said));
    match said.as_str() {
        "" => None,
        WORKBENCHES_READY => Some(ArmWorkbenches::Ready),
        _ => Some(ArmWorkbenches::Missing(said)),
    }
}

async fn say_goodbye(mut socket: WebSocket, why: Goodbye) {
    let _ = timeout(GOODBYE_WAIT, async {
        if socket.send(Message::Close(Some(why.frame()))).await.is_ok() {
            // Closed at once, the connection could be reset before the arm has read the reason.
            while let Some(Ok(_)) = socket.recv().await {}
        }
    })
    .await;
}
