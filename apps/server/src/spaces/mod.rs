pub mod create_agent;
pub mod fs;
pub mod git;
pub mod profiles;
pub mod schema;
pub mod snapshot;

use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use tokio::sync::mpsc;
use tokio::time::Instant;
use tracing::{error, warn};

use crate::events::EventHub;
use crate::runtime::{Runtime, RuntimeEvent, TurnRequest};
use crate::storage::Storage;
use crate::types::{RunError, RunOutcome};

/// How long a runtime may take to close its session after it reports the end of a turn.
const RUNTIME_CLOSE_LIMIT: Duration = Duration::from_secs(10);

/// Run one turn and record its events. The run stays active until the runtime returns, so the next
/// message in the thread finds the session closed and the agent's memory saved.
pub fn spawn_runtime_turn(
    storage: Storage,
    hub: EventHub,
    runtime: Arc<dyn Runtime>,
    req: TurnRequest,
) {
    spawn_turn_with_close_limit(storage, hub, runtime, req, RUNTIME_CLOSE_LIMIT);
}

fn spawn_turn_with_close_limit(
    storage: Storage,
    hub: EventHub,
    runtime: Arc<dyn Runtime>,
    req: TurnRequest,
    close_limit: Duration,
) {
    let space_id = req.space_id.clone();
    let thread_id = req.thread_id.clone();
    let run_id = req.run_id.clone();

    let (tx, mut rx) = mpsc::channel::<RuntimeEvent>(64);

    let rt_run = runtime.clone();
    let req_clone = req.clone();
    tokio::spawn(async move {
        rt_run.run_turn(req_clone, tx).await;
    });

    let runtime_done = runtime.clone();
    tokio::spawn(async move {
        let mut finished = None;
        let mut close_deadline = None;
        while let Some(ev) = next_event(&mut rx, close_deadline, &run_id).await {
            match ev {
                RuntimeEvent::RunStarted => {
                    match storage.record_run_started(&space_id, &thread_id, &run_id) {
                        Ok(Some(env)) => hub.publish(env).await,
                        Ok(None) => {}
                        Err(err) => {
                            error!(error = %err, run_id = %run_id, "failed to persist run.started")
                        }
                    }
                }
                RuntimeEvent::MessageCreated {
                    message_id,
                    role,
                    text,
                } => {
                    match storage.record_assistant_message_created(
                        &space_id,
                        &thread_id,
                        &run_id,
                        &message_id,
                        &role,
                        &text,
                    ) {
                        Ok(env) => hub.publish(env).await,
                        Err(err) => {
                            error!(error = %err, run_id = %run_id, "failed to persist message.created")
                        }
                    }
                }
                RuntimeEvent::MessageDelta { message_id, text } => {
                    match storage.record_message_delta(
                        &space_id,
                        &thread_id,
                        &run_id,
                        &message_id,
                        &text,
                    ) {
                        Ok(env) => hub.publish(env).await,
                        Err(err) => {
                            error!(error = %err, run_id = %run_id, "failed to persist message.delta")
                        }
                    }
                }
                RuntimeEvent::MessageCompleted { message_id, text } => {
                    match storage.record_message_completed(
                        &space_id,
                        &thread_id,
                        &run_id,
                        &message_id,
                        &text,
                    ) {
                        Ok(env) => hub.publish(env).await,
                        Err(err) => {
                            error!(error = %err, run_id = %run_id, "failed to persist message.completed")
                        }
                    }
                }
                RuntimeEvent::ToolStarted {
                    tool_call_id,
                    name,
                    summary,
                } => {
                    let data = json!({
                        "tool_call_id": tool_call_id,
                        "name": name,
                        "summary": summary
                    });
                    match storage.record_simple_event(
                        &space_id,
                        &thread_id,
                        Some(&run_id),
                        "tool.started",
                        &data,
                    ) {
                        Ok(env) => hub.publish(env).await,
                        Err(err) => {
                            error!(error = %err, run_id = %run_id, "failed to persist tool.started")
                        }
                    }
                }
                RuntimeEvent::ToolFinished {
                    tool_call_id,
                    is_error,
                    summary,
                } => {
                    let data = json!({
                        "tool_call_id": tool_call_id,
                        "is_error": is_error,
                        "summary": summary
                    });
                    match storage.record_simple_event(
                        &space_id,
                        &thread_id,
                        Some(&run_id),
                        "tool.finished",
                        &data,
                    ) {
                        Ok(env) => hub.publish(env).await,
                        Err(err) => {
                            error!(error = %err, run_id = %run_id, "failed to persist tool.finished")
                        }
                    }
                }
                RuntimeEvent::RunUsage {
                    input_tokens,
                    output_tokens,
                } => {
                    match storage.record_run_usage(
                        &space_id,
                        &thread_id,
                        &run_id,
                        input_tokens,
                        output_tokens,
                    ) {
                        Ok(env) => hub.publish(env).await,
                        Err(err) => {
                            error!(error = %err, run_id = %run_id, "failed to persist run.usage")
                        }
                    }
                }
                RuntimeEvent::UsageRecorded(rec) => {
                    if let Err(err) = storage.record_usage_deduped(&rec) {
                        error!(error = %err, run_id = %run_id, "failed to persist deduplicated usage record");
                    }
                }
                RuntimeEvent::NativeSessionUpdated { native_session_id } => {
                    if let Err(err) =
                        storage.update_native_session_id(&space_id, &thread_id, &native_session_id)
                    {
                        error!(error = %err, run_id = %run_id, "failed to persist native_session_id");
                    }
                }
                RuntimeEvent::RunFinished { outcome, error } => {
                    if finished.is_none() {
                        finished = Some((outcome, error));
                        close_deadline = Some(Instant::now() + close_limit);
                    }
                }
            }
        }
        drop(rx);

        let (outcome, run_error) = finished.unwrap_or_else(|| {
            let err = RunError {
                code: "runtime_stopped".to_string(),
                message: "Runtime ended without emitting a terminal event".to_string(),
            };
            (RunOutcome::Failed, Some(err))
        });
        match storage.record_run_finished(
            &space_id,
            &thread_id,
            &run_id,
            outcome.clone(),
            run_error,
        ) {
            Ok(Some(env)) => hub.publish(env).await,
            Ok(None) => {}
            Err(err) => {
                error!(error = %err, run_id = %run_id, "failed to persist run.finished")
            }
        }

        let succeeded = matches!(outcome, RunOutcome::Succeeded);
        crate::git::finish_run_git(&storage, &run_id, succeeded);
        let resume_thread = thread_id.clone();
        crate::plans::on_child_run_finished(
            storage.clone(),
            hub.clone(),
            runtime_done.clone(),
            space_id.clone(),
            thread_id,
            run_id,
            outcome,
        )
        .await;
        crate::plans::drain_parent_resumes(
            storage.clone(),
            hub.clone(),
            runtime_done.clone(),
            &space_id,
            Some(&resume_thread),
        )
        .await;
        crate::git::resume_deferred_turns(storage, hub, runtime_done, &space_id);
    });
}

/// The next event, or `None` once the runtime returns or misses its deadline to close.
async fn next_event(
    rx: &mut mpsc::Receiver<RuntimeEvent>,
    close_deadline: Option<Instant>,
    run_id: &str,
) -> Option<RuntimeEvent> {
    let Some(deadline) = close_deadline else {
        return rx.recv().await;
    };
    match tokio::time::timeout_at(deadline, rx.recv()).await {
        Ok(event) => event,
        Err(_) => {
            warn!(
                run_id,
                "runtime did not close in time after the end of the turn"
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use tempfile::TempDir;

    use super::*;

    /// Reports two endings, then never returns.
    struct NeverReturns;

    #[async_trait]
    impl Runtime for NeverReturns {
        async fn run_turn(&self, _req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>) {
            for outcome in [RunOutcome::Succeeded, RunOutcome::Failed] {
                let _ = sink
                    .send(RuntimeEvent::RunFinished {
                        outcome,
                        error: None,
                    })
                    .await;
            }
            std::future::pending::<()>().await;
        }

        async fn cancel(&self, _run_id: &str) {}
    }

    #[tokio::test]
    async fn run_ends_with_its_first_outcome_when_the_runtime_never_returns() {
        let tmp = TempDir::new().unwrap();
        let storage = Storage::open(&tmp.path().join("polvo.sqlite3")).unwrap();
        let dir = tmp.path().to_string_lossy().to_string();
        let (space, thread_id) = storage.upsert_dev_space("dev", &dir, &dir).unwrap();
        let sent = storage
            .enqueue_send(&space.id, "owner", "q1", &thread_id, "hello", "hash")
            .unwrap();

        spawn_turn_with_close_limit(
            storage.clone(),
            EventHub::new(),
            Arc::new(NeverReturns),
            TurnRequest {
                space_id: space.id.clone(),
                thread_id: thread_id.clone(),
                run_id: sent.ack.run_id,
                ..Default::default()
            },
            Duration::from_millis(20),
        );

        let status = || {
            let snapshot = storage.get_thread_snapshot(&space.id, &thread_id).unwrap();
            snapshot.runs[0].status.clone()
        };
        for _ in 0..200 {
            if status() != "queued" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(status(), "succeeded");
    }
}
