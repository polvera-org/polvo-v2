use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::mpsc;

use super::acp::{ANTIGRAVITY_NOT_SUPPORTED, NETWORK_OFF, SIGN_IN_ENDED};
use super::{Runtime, RuntimeEvent, Steered, TurnRequest};
use crate::spaces::schema::load_and_validate_space;
use crate::storage::Storage;
use crate::types::{ModelFallback, RunError, RunId, RunOutcome};

const MAX_ERRORS: usize = 3;

#[derive(Clone)]
pub struct FallbackRuntime {
    inner: Arc<dyn Runtime>,
    storage: Storage,
}

impl FallbackRuntime {
    pub fn new(inner: Arc<dyn Runtime>, storage: Storage) -> Self {
        Self { inner, storage }
    }
}

#[async_trait]
impl Runtime for FallbackRuntime {
    async fn run_turn(&self, req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>) {
        let chain = load_chain(&self.storage, &req);
        if chain.len() <= 1 {
            self.inner.run_turn(req, sink).await;
            return;
        }
        let _ = sink.send(RuntimeEvent::RunStarted).await;
        let mut last_error = None;
        for (index, step) in chain.iter().enumerate() {
            let switched = index > 0 && chain[index - 1].harness != step.harness;
            if try_model(&self.inner, &req, step, switched, &sink, &mut last_error).await {
                return;
            }
        }
        let _ = sink
            .send(RuntimeEvent::RunFinished {
                outcome: RunOutcome::Failed,
                error: last_error,
            })
            .await;
    }

    async fn cancel(&self, run_id: &RunId) {
        self.inner.cancel(run_id).await;
    }

    fn can_steer(&self, run_id: &RunId) -> bool {
        self.inner.can_steer(run_id)
    }

    async fn steer(&self, run_id: &RunId, text: &str) -> Steered {
        self.inner.steer(run_id, text).await
    }
}

/// True when the turn has ended.
async fn try_model(
    inner: &Arc<dyn Runtime>,
    req: &TurnRequest,
    step: &ModelFallback,
    switched: bool,
    sink: &mpsc::Sender<RuntimeEvent>,
    last_error: &mut Option<RunError>,
) -> bool {
    let mut attempt_req = req.clone();
    attempt_req.harness_override = Some(step.harness.clone());
    attempt_req.model_override = Some(step.model.clone());
    attempt_req.account_override = step.account_alias.clone();
    if switched {
        attempt_req.native_session_id = None;
    }
    for attempt in 0..MAX_ERRORS {
        let Err(error) = run_attempt(inner, attempt_req.clone(), sink).await else {
            return true;
        };
        // An action is never repeated by itself, and a new attempt starts the turn again and
        // could call it again. So the turn ends here, and `turns` adds to its error why.
        if req.ran_an_action.load(Ordering::Relaxed) {
            let (outcome, error) = (RunOutcome::Failed, Some(error));
            let _ = sink
                .send(RuntimeEvent::RunFinished { outcome, error })
                .await;
            return true;
        }
        let repeats = error.is_limit()
            || matches!(
                error.code.as_str(),
                ANTIGRAVITY_NOT_SUPPORTED | NETWORK_OFF | SIGN_IN_ENDED
            );
        // Once an attempt reached the agent, the turn did. An error from before the message would say
        // that it did not, and the next turn would bring the message again.
        let reached = (last_error.as_ref()).is_some_and(|last| !last.is_before_the_message());
        // Nor does a refusal of the fallback say why an earlier model failed.
        let refused = error.code == ANTIGRAVITY_NOT_SUPPORTED && last_error.is_some();
        if !(refused || reached && error.is_before_the_message()) {
            *last_error = Some(error);
        }
        if repeats {
            return false;
        }
        if attempt + 1 < MAX_ERRORS {
            tokio::time::sleep(backoff(attempt)).await;
        }
    }
    false
}

/// Runs one attempt and passes its events on as they happen, because the work of a failed attempt is
/// real too. The end of a failed attempt, and its session, are not those of the turn, so they stay here.
/// An agent that was stopped for its own length is the end of the turn, with its session.
async fn run_attempt(
    inner: &Arc<dyn Runtime>,
    req: TurnRequest,
    sink: &mpsc::Sender<RuntimeEvent>,
) -> Result<(), RunError> {
    let (tx, mut rx) = mpsc::channel(64);
    let runtime = inner.clone();
    let handle = tokio::spawn(async move {
        runtime.run_turn(req, tx).await;
    });
    let mut session = None;
    let mut finished = None;
    while let Some(event) = rx.recv().await {
        match event {
            RuntimeEvent::RunStarted => {}
            RuntimeEvent::NativeSessionUpdated { .. } => session = Some(event),
            RuntimeEvent::RunFinished { outcome, error } => finished = Some((outcome, error)),
            event => {
                let _ = sink.send(event).await;
            }
        }
    }
    let _ = handle.await;
    let failed = |message: &str| RunError {
        code: "model_failed".to_string(),
        message: message.to_string(),
    };
    let (outcome, error) = finished.ok_or_else(|| failed("The model ended without a result"))?;
    let stopped = error.as_ref().is_some_and(RunError::is_own_stop);
    if outcome == RunOutcome::Failed && !stopped {
        return Err(error.unwrap_or_else(|| failed("The model failed without an error message")));
    }
    for event in session
        .into_iter()
        .chain([RuntimeEvent::RunFinished { outcome, error }])
    {
        let _ = sink.send(event).await;
    }
    Ok(())
}

fn load_chain(storage: &Storage, req: &TurnRequest) -> Vec<ModelFallback> {
    let Ok(Some(space)) = storage.get_space(&req.space_id) else {
        return Vec::new();
    };
    if space.root_path.is_empty() {
        return Vec::new();
    }
    let Ok(loaded) = load_and_validate_space(std::path::Path::new(&space.root_path), &req.space_id)
    else {
        return Vec::new();
    };
    let Some(agent) = loaded
        .agents
        .into_iter()
        .find(|agent| agent.id == req.agent_id)
    else {
        return Vec::new();
    };
    let mut chain = vec![ModelFallback {
        model: agent.model,
        account_alias: agent.account_alias,
        harness: agent.harness,
    }];
    chain.extend(agent.fallbacks.into_iter().take(2));
    chain
}

fn backoff(attempt: usize) -> Duration {
    Duration::from_secs(1 << attempt)
}

#[cfg(test)]
mod tests {
    use super::backoff;

    #[test]
    fn backoff_doubles_each_retry() {
        assert_eq!(backoff(0).as_secs(), 1);
        assert_eq!(backoff(1).as_secs(), 2);
    }
}
