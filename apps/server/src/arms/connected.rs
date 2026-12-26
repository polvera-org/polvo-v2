use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use anyhow::Result;
use axum::extract::ws::{CloseFrame, Message, WebSocket};
use tokio::sync::oneshot::{Receiver, Sender, channel};
use tokio::time::{Instant, timeout};

use super::{PING_EVERY, REMOVED, REPLACED, SILENCE};
use crate::storage::Storage;
use crate::types::{Arm, ArmId, ArmState};

/// How long an arm has to read why the hub ends its connection.
const GOODBYE_WAIT: Duration = Duration::from_secs(5);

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

/// The arms that are connected now. An arm is online while it is here.
#[derive(Clone)]
pub struct ConnectedArms {
    storage: Storage,
    /// Who takes an arm out for a `Goodbye` also sends it.
    open: Arc<Mutex<HashMap<ArmId, Sender<Goodbye>>>>,
}

impl ConnectedArms {
    pub fn new(storage: Storage) -> Self {
        Self {
            storage,
            open: Arc::default(),
        }
    }

    /// Every arm of the hub, the oldest first.
    pub fn list(&self) -> Result<Vec<Arm>> {
        let mut arms = self.storage.arms()?;
        let open = self.open();
        for arm in &mut arms {
            if open.contains_key(&arm.id) {
                arm.state = ArmState::Online;
            }
        }
        Ok(arms)
    }

    /// Ends the connection of an arm, if it has one.
    pub fn end(&self, arm: &ArmId, why: Goodbye) {
        if let Some(connection) = self.open().remove(arm) {
            let _ = connection.send(why);
        }
    }

    /// Tells the open pages of every space to load the arms again.
    pub fn changed(&self) {
        self.storage.event_streams.publish_to_all("arms.changed");
    }

    /// Keeps an arm online until its connection ends. All that counts is that something arrives:
    /// nothing the arm sends is read.
    pub async fn hold(&self, mut socket: WebSocket, arm: ArmId) {
        let mut goodbye = self.enter(&arm);
        self.save_seen(&arm);
        let mut saved = Instant::now();
        self.changed();
        loop {
            tokio::select! {
                why = &mut goodbye => {
                    if let Ok(why) = why {
                        say_goodbye(socket, why).await;
                    }
                    return;
                }
                heard = timeout(SILENCE, socket.recv()) => {
                    let Ok(Some(Ok(_))) = heard else { break };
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
    fn enter(&self, arm: &ArmId) -> Receiver<Goodbye> {
        let (sender, goodbye) = channel();
        if let Some(old) = self.open().insert(arm.clone(), sender) {
            let _ = old.send(Goodbye::Replaced);
        }
        goodbye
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

    /// Also finds an arm that was removed after its token was checked and before it was in `open`.
    fn save_seen(&self, arm: &ArmId) {
        match self.storage.save_arm_seen(arm) {
            Ok(true) => {}
            Ok(false) => self.end(arm, Goodbye::Removed),
            Err(err) => {
                tracing::warn!(arm_id = %arm, error = %format!("{err:#}"), "failed to save when an arm was last seen");
            }
        }
    }

    fn open(&self) -> MutexGuard<'_, HashMap<ArmId, Sender<Goodbye>>> {
        self.open.lock().expect("connected arms mutex poisoned")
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
