//! One way to reach a running turn with a text, for every runtime.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::{mpsc, oneshot};

use super::Steered;
use super::turn_context::without_fences;
use crate::types::RunId;

/// A text for a running turn. A reply that is dropped says that the agent did not take it.
pub struct Steer {
    pub text: String,
    pub reply: oneshot::Sender<Steered>,
}

/// The runs that take a text now.
#[derive(Clone, Default)]
pub struct Steers(Arc<Mutex<HashMap<RunId, mpsc::UnboundedSender<Steer>>>>);

impl Steers {
    /// The texts for a run arrive here, until the caller drops it.
    pub fn open(&self, run_id: &RunId) -> OpenSteers {
        let (sender, receiver) = mpsc::unbounded_channel();
        self.0.lock().unwrap().insert(run_id.clone(), sender);
        OpenSteers {
            steers: self.clone(),
            run_id: run_id.clone(),
            receiver,
        }
    }

    pub fn is_open(&self, run_id: &RunId) -> bool {
        self.0.lock().unwrap().contains_key(run_id)
    }

    pub async fn steer(&self, run_id: &RunId, text: &str) -> Steered {
        let (reply, answer) = oneshot::channel();
        let text = without_fences(text);
        if let Some(run) = self.0.lock().unwrap().get(run_id) {
            let _ = run.send(Steer { text, reply });
        } else {
            return Steered::NotTaken;
        }
        answer.await.unwrap_or(Steered::NotTaken)
    }
}

pub struct OpenSteers {
    steers: Steers,
    run_id: RunId,
    receiver: mpsc::UnboundedReceiver<Steer>,
}

impl OpenSteers {
    /// A dropped call loses nothing.
    pub async fn next(&mut self) -> Option<Steer> {
        self.receiver.recv().await
    }
}

impl Drop for OpenSteers {
    fn drop(&mut self) {
        self.steers.0.lock().unwrap().remove(&self.run_id);
    }
}
