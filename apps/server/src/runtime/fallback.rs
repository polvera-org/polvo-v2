use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::mpsc;

use super::acp::NETWORK_OFF;
use super::{Runtime, RuntimeEvent, TurnRequest};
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
}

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
        match run_buffered(inner, attempt_req.clone()).await {
            Attempt::Succeeded(events) | Attempt::Cancelled(events) => {
                forward(sink, events).await;
                return true;
            }
            Attempt::Failed(error) => {
                let repeats = is_limit_error(&error) || error.code == NETWORK_OFF;
                *last_error = Some(error);
                if repeats {
                    return false;
                }
                if attempt + 1 < MAX_ERRORS {
                    tokio::time::sleep(backoff(attempt)).await;
                }
            }
        }
    }
    false
}

enum Attempt {
    Succeeded(Vec<RuntimeEvent>),
    Cancelled(Vec<RuntimeEvent>),
    Failed(RunError),
}

async fn run_buffered(inner: &Arc<dyn Runtime>, req: TurnRequest) -> Attempt {
    let (tx, mut rx) = mpsc::channel(64);
    let runtime = inner.clone();
    let handle = tokio::spawn(async move {
        runtime.run_turn(req, tx).await;
    });
    let mut events = Vec::new();
    let mut finished = None;
    while let Some(event) = rx.recv().await {
        if let RuntimeEvent::RunFinished { outcome, error } = &event {
            finished = Some((*outcome, error.clone()));
        }
        if !matches!(event, RuntimeEvent::RunStarted) {
            events.push(event);
        }
    }
    let _ = handle.await;
    match finished {
        Some((RunOutcome::Succeeded, _)) => Attempt::Succeeded(events),
        Some((RunOutcome::Cancelled | RunOutcome::Interrupted, _)) => Attempt::Cancelled(events),
        Some((_, Some(error))) => Attempt::Failed(error),
        Some((_, None)) => Attempt::Failed(RunError {
            code: "model_failed".to_string(),
            message: "The model failed without an error message".to_string(),
        }),
        None => Attempt::Failed(RunError {
            code: "model_failed".to_string(),
            message: "The model ended without a result".to_string(),
        }),
    }
}

async fn forward(sink: &mpsc::Sender<RuntimeEvent>, events: Vec<RuntimeEvent>) {
    for event in events {
        let _ = sink.send(event).await;
    }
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

pub fn is_limit_error(error: &RunError) -> bool {
    let text = format!("{} {}", error.code, error.message).to_ascii_lowercase();
    [
        "quota",
        "rate limit",
        "rate_limit",
        "429",
        "insufficient",
        "usage_limit",
        "limit exceeded",
        "credit",
    ]
    .iter()
    .any(|needle| text.contains(needle))
}

fn backoff(attempt: usize) -> Duration {
    Duration::from_secs(1 << attempt)
}

#[cfg(test)]
mod tests {
    use super::{backoff, is_limit_error};
    use crate::types::RunError;

    #[test]
    fn detects_quota_and_rate_limit_errors() {
        assert!(is_limit_error(&RunError {
            code: "provider".into(),
            message: "subscription_sharing_usage_limit_exceeded".into(),
        }));
        assert!(!is_limit_error(&RunError {
            code: "acp_unavailable".into(),
            message: "guest process closed".into(),
        }));
    }

    #[test]
    fn backoff_doubles_each_retry() {
        assert_eq!(backoff(0).as_secs(), 1);
        assert_eq!(backoff(1).as_secs(), 2);
    }
}
