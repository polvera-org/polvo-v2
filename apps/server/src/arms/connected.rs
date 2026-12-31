use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use anyhow::Result;
use axum::extract::ws::{CloseFrame, Message, WebSocket};
use tokio::sync::mpsc;
use tokio::sync::oneshot::{Receiver, Sender, channel};
use tokio::time::{Instant, timeout, timeout_at};

use super::join::printable;
use super::streams::{StreamId, Streams};
use super::update::{Release, step_said};
use super::workbenches::AtWork;
use super::{GOODBYE_WAIT, PING_EVERY, REMOVED, REPLACED, SILENCE, VERSION, WORKBENCHES_READY};
use crate::storage::Storage;
use crate::types::{
    Arm, ArmId, ArmState, ArmUpdate, ArmUpdateState, ArmUpdateStep, ArmWorkbenches,
};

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

/// An arm that the hub refused for its version.
#[derive(Clone, PartialEq)]
struct Refused {
    /// The version that it named, if it named one.
    version: Option<String>,
    /// The owner's wish for an update is a state of this, so it ends with it.
    update: Option<ArmUpdateStep>,
}

/// The arms that are connected now. An arm is online while it is here.
#[derive(Clone)]
pub struct ConnectedArms {
    pub(super) storage: Storage,
    /// Who takes an arm out for a `Goodbye` also sends it.
    open: Arc<Mutex<HashMap<ArmId, Connection>>>,
    outdated: Arc<Mutex<HashMap<ArmId, Refused>>>,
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
            } else if let Some(refused) = outdated.get(&arm.id) {
                arm.state = ArmState::NeedsUpdate;
                arm.update = Some(ArmUpdate {
                    arm_version: refused.version.clone(),
                    hub_version: VERSION.to_string(),
                    step: refused.update.clone(),
                });
            }
        }
        Ok(arms)
    }

    /// Notes that the hub refused an arm, which takes no other version than its own. The arm is
    /// listed as `needs_update` until it connects with the right one. `said` is what it said of an
    /// update. True: the owner wants it to update.
    pub fn refused(&self, arm: &ArmId, version: Option<&str>, said: Option<&[u8]>) -> bool {
        let hub = Release::parse(VERSION);
        let older = version
            .and_then(Release::parse)
            .is_some_and(|theirs| Some(theirs) < hub);
        let mut now = Refused {
            version: version.map(str::to_string),
            update: said.and_then(step_said).filter(|_| older),
        };
        let mut outdated = self.outdated();
        let before = outdated.get(arm);
        // An arm that is ready says nothing new of the owner's wish, or of how the last one ended.
        if now.update == Some(ArmUpdateState::Ready.into())
            && let Some(update) = before.and_then(|before| before.update.clone())
        {
            now.update = Some(update);
        }
        // Also when only the arm says so: it is in the middle of an update that the owner asked for,
        // and a hub that restarted since learns of the wish from it.
        let wanted = now.update.as_ref().is_some_and(is_wanted);
        // It asks again and again, which is news only the first time.
        let news = before != Some(&now);
        outdated.insert(arm.clone(), now);
        drop(outdated);
        if news {
            self.changed();
        }
        wanted
    }

    /// The owner wants this arm to update itself. An error is the sentence for why it cannot.
    pub fn ask_update(&self, arm: &ArmId) -> Result<(), &'static str> {
        let mut outdated = self.outdated();
        let refused = outdated.get_mut(arm).ok_or(
            "This arm needs no update, or it has not asked the hub since the hub started. Look \
             again in a minute.",
        )?;
        let update = refused.update.as_mut().ok_or(
            "This arm cannot update itself: its Polvo is newer than the hub's, is too old for \
             that, or runs without its service. Update the older of the two by hand.",
        )?;
        if !is_wanted(update) {
            *update = ArmUpdateState::Asked.into();
            drop(outdated);
            self.changed();
        }
        Ok(())
    }

    /// Ends the connection of an arm, if it has one, and forgets that it was refused and a wish to
    /// update it.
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
    fn outdated(&self) -> MutexGuard<'_, HashMap<ArmId, Refused>> {
        self.outdated.lock().expect("outdated arms mutex poisoned")
    }
}

/// Whether the owner asked for it and it has not ended.
fn is_wanted(update: &ArmUpdateStep) -> bool {
    use ArmUpdateState::{Asked, Installing, WaitingForPackage};
    matches!(update.state, Asked | WaitingForPackage | Installing)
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
