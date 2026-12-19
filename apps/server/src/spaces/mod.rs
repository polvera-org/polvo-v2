pub mod create_agent;
pub mod fs;
pub mod git;
pub mod profiles;
pub mod schema;
pub mod snapshot;

use std::sync::Arc;

use serde_json::json;
use tokio::sync::mpsc;
use tracing::error;

use crate::events::EventHub;
use crate::runtime::{Runtime, RuntimeEvent, TurnRequest};
use crate::storage::Storage;
use crate::types::{RunError, RunOutcome};

pub fn spawn_runtime_turn(
    storage: Storage,
    hub: EventHub,
    runtime: Arc<dyn Runtime>,
    req: TurnRequest,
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
        let mut saw_terminal = false;
        let mut terminal_outcome = None;
        while let Some(ev) = rx.recv().await {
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
                    saw_terminal = true;
                    terminal_outcome = Some(outcome.clone());
                    match storage
                        .record_run_finished(&space_id, &thread_id, &run_id, outcome, error)
                    {
                        Ok(Some(env)) => hub.publish(env).await,
                        Ok(None) => {}
                        Err(err) => {
                            error!(error = %err, run_id = %run_id, "failed to persist run.finished")
                        }
                    }
                }
            }
        }

        if !saw_terminal {
            let err = RunError {
                code: "runtime_stopped".to_string(),
                message: "Runtime ended without emitting a terminal event".to_string(),
            };
            terminal_outcome = Some(RunOutcome::Failed);
            if let Ok(Some(env)) = storage.record_run_finished(
                &space_id,
                &thread_id,
                &run_id,
                RunOutcome::Failed,
                Some(err),
            ) {
                hub.publish(env).await;
            }
        }
        if let Some(outcome) = terminal_outcome {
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
        }
    });
}
