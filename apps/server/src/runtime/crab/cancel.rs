//! One way to cancel a run, for every runtime.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::watch;

use crate::types::{RunError, RunId, RunOutcome};

/// The value of a run turns true when it is cancelled, which can happen before the run starts.
#[derive(Clone, Default)]
pub struct Cancels(Arc<Mutex<HashMap<RunId, watch::Sender<bool>>>>);

impl Cancels {
    pub fn signal(&self, run_id: &RunId) -> watch::Receiver<bool> {
        let mut runs = self.0.lock().unwrap();
        runs.entry(run_id.clone()).or_default().subscribe()
    }

    pub fn cancel(&self, run_id: &RunId) {
        let mut runs = self.0.lock().unwrap();
        runs.entry(run_id.clone()).or_default().send_replace(true);
    }

    /// Forgets a run at its end. A cancelled run ends as cancelled, whatever else happened to it.
    pub fn end_run(
        &self,
        run_id: &RunId,
        cancel: &watch::Receiver<bool>,
        end: (RunOutcome, Option<RunError>),
    ) -> (RunOutcome, Option<RunError>) {
        self.0.lock().unwrap().remove(run_id);
        if *cancel.borrow() {
            return (RunOutcome::Cancelled, None);
        }
        end
    }
}

/// Waits until the run is cancelled.
pub async fn cancelled(cancel: &mut watch::Receiver<bool>) {
    let _ = cancel.wait_for(|cancelled| *cancelled).await;
}
