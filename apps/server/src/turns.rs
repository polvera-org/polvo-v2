use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use anyhow::Result;
use futures_util::future::{BoxFuture, FutureExt};
use sandcrab_workflow::Engine;
use serde_json::json;
use tokio::sync::{Notify, mpsc};
use tokio::task::JoinHandle;
use tokio::time::Instant;
use tracing::{error, warn};

use crate::chat_folders::keep_tool_image;
use crate::runtime::handoff::outside_prompt;
use crate::runtime::team_tools::{Delegate, DelegatedTask, StartWorkflow, WorkflowCall};
use crate::runtime::{Runtime, RuntimeEvent, Steered, TurnRequest};
use crate::spaces::task_changes::note_tasks_of_space;
use crate::storage::{DoneTask, EnqueueSendResult, Storage};
use crate::types::{
    EventEnvelope, QueuedMessage, QueuedMessageId, RunError, RunId, RunOutcome, SpaceId, Started,
    ThreadId, ToolImage,
};

/// How long a runtime may take to close its session after it reports the end of a turn.
const RUNTIME_CLOSE_LIMIT: Duration = Duration::from_secs(10);

/// Runs agent turns on one server's storage and runtime.
#[derive(Clone)]
pub struct Turns {
    pub storage: Storage,
    pub runtime: Arc<dyn Runtime>,
    hooks: TurnHooks,
    data_dir: PathBuf,
    /// The workflow engine of this server, once `workflows::open` has built it. A turn starts
    /// workflows and a workflow step starts turns: the engine holds the turns, and the turns only
    /// know the way to the engine, which is gone with whoever opened it.
    workflows: Arc<OnceLock<Weak<Engine>>>,
    /// The chats whose queued messages the owner asked to send now: the end of the turn that was
    /// stopped for it sends them, though it did not succeed. See `message_queue`.
    pub(crate) send_now: Arc<Mutex<HashSet<ThreadId>>>,
    /// The queued messages that a running turn is asked to take now. Until it answers they go on
    /// waiting, but nobody can take one out: the agent may already have it.
    offered: Arc<Mutex<HashSet<QueuedMessageId>>>,
    /// Woken when there may be work for the events of extensions: a webhook saved one, the run of
    /// one ended, or the owner changed what they start. See `workflows::dispatch_events`.
    pub events_due: Arc<Notify>,
}

/// What `workflows` and `delegation` do around a turn. `http` passes it in, because they sit
/// above turns.
#[derive(Clone, Copy)]
pub struct TurnHooks {
    pub after_turn: fn(Turns, FinishedTurn) -> BoxFuture<'static, ()>,
    pub delegate: fn(&Turns, DelegatedTask<'_>) -> Result<Started>,
    pub start_workflow: fn(&Turns, WorkflowCall<'_>) -> Result<sandcrab_workflow::RunId>,
    /// Raises the event of each task that moved to done.
    pub tasks_done: fn(&Turns, &SpaceId, &[DoneTask]),
}

pub struct FinishedTurn {
    pub space_id: SpaceId,
    pub thread_id: ThreadId,
    pub run_id: RunId,
    pub outcome: RunOutcome,
}

impl Turns {
    pub fn new(
        storage: Storage,
        runtime: Arc<dyn Runtime>,
        hooks: TurnHooks,
        data_dir: PathBuf,
    ) -> Self {
        Self {
            storage,
            runtime,
            hooks,
            data_dir,
            workflows: Arc::default(),
            send_now: Arc::default(),
            offered: Arc::default(),
            events_due: Arc::default(),
        }
    }

    /// Run the turn that a message has just queued, unless it was queued before.
    pub fn start(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        text: String,
        queued: EnqueueSendResult,
    ) {
        self.start_with_task(space_id, thread_id, None, text, queued);
    }

    /// As [`Turns::start`], for a text from outside that comes with a task of a workflow. The
    /// task stands before the text and outside its mark: the owner approved it.
    pub fn start_with_task(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        task: Option<&str>,
        text: String,
        queued: EnqueueSendResult,
    ) {
        if queued.replayed {
            return;
        }
        // Every harness gets it marked, also in a session that goes on: none has a role for it.
        let text = match &queued.source {
            Some(source) => outside_prompt(source, &text),
            None => text,
        };
        let text = match task {
            Some(task) => format!("{}\n\n{text}", task.trim()),
            None => text,
        };
        let req = TurnRequest {
            space_id: space_id.clone(),
            agent_id: queued.agent_id,
            thread_id: thread_id.clone(),
            run_id: queued.ack.run_id,
            text,
            native_session_id: queued.native_session_id,
            project_dir: queued.project_dir,
            readonly_dir: queued.readonly_dir,
            delegate: Some(self.delegate()),
            start_workflow: Some(self.start_workflow()),
            ..Default::default()
        };
        tokio::spawn(run_turn(
            self.clone(),
            req,
            queued.events,
            RUNTIME_CLOSE_LIMIT,
        ));
    }

    /// Takes a waiting message out. `None` when it does not wait any more: it was sent, removed, or
    /// offered to the running turn.
    pub fn remove_queued(
        &self,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        id: &QueuedMessageId,
    ) -> Result<Option<QueuedMessage>> {
        let offered = self.offered.lock().unwrap_or_else(|e| e.into_inner());
        if offered.contains(id) {
            return Ok(None);
        }
        self.storage.remove_queued(space_id, thread_id, id)
    }

    /// Offers all that waits in a chat to its running turn, as one message. Once the agent has it,
    /// it is a message of the turn; else it goes on waiting for the end of the turn.
    async fn offer_queue(self, space_id: SpaceId, thread_id: ThreadId, run_id: RunId) {
        let offer = match Offer::of_all_that_waits(&self, &space_id, &thread_id, &run_id) {
            Ok(offer) => offer,
            Err(err) => return error!(error = %err, %run_id, "failed to read the queued messages"),
        };
        if offer.text.is_empty() || self.runtime.steer(&run_id, &offer.text).await != Steered::Taken
        {
            return;
        }
        let saved =
            (self.storage).record_steered(&space_id, &thread_id, &run_id, &offer.ids, &offer.text);
        if let Err(err) = saved {
            error!(error = %err, %run_id, "failed to save a message that the agent took");
        }
    }

    /// Where this server keeps its data.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// The workflow engine of this server, if it has one and it is still there.
    pub fn workflows(&self) -> Option<Arc<Engine>> {
        self.workflows.get()?.upgrade()
    }

    /// Gives these turns their engine. Returns whether they had none.
    pub fn set_workflows(&self, engine: &Arc<Engine>) -> bool {
        self.workflows.set(Arc::downgrade(engine)).is_ok()
    }

    /// Raises the events of what `spaces::task_changes` found.
    pub fn tasks_done(&self, space_id: &SpaceId, done: &[DoneTask]) {
        (self.hooks.tasks_done)(self, space_id, done);
    }

    /// Lets an agent give a task to a teammate during a turn.
    pub fn delegate(&self) -> Delegate {
        let turns = self.clone();
        Arc::new(move |task| (turns.hooks.delegate)(&turns, task))
    }

    /// Lets an agent start a workflow during a turn.
    pub fn start_workflow(&self) -> StartWorkflow {
        let turns = self.clone();
        Arc::new(move |call| (turns.hooks.start_workflow)(&turns, call))
    }
}

/// Queued messages that nobody can take out while a turn is asked to take them.
struct Offer<'a> {
    turns: &'a Turns,
    ids: Vec<QueuedMessageId>,
    text: String,
}

impl<'a> Offer<'a> {
    fn of_all_that_waits(
        turns: &'a Turns,
        space_id: &SpaceId,
        thread_id: &ThreadId,
        run_id: &RunId,
    ) -> Result<Self> {
        // Held over the read, so that none is taken out in between.
        let mut offered = turns.offered.lock().unwrap_or_else(|e| e.into_inner());
        let (ids, text) = (turns.storage).queue_for_run(space_id, thread_id, run_id)?;
        offered.extend(ids.iter().cloned());
        Ok(Self { turns, ids, text })
    }
}

impl Drop for Offer<'_> {
    fn drop(&mut self) {
        let mut offered = self.turns.offered.lock().unwrap_or_else(|e| e.into_inner());
        self.ids.iter().for_each(|id| {
            offered.remove(id);
        });
    }
}

/// Run one turn and record its events. The run stays active until the runtime returns, so the next
/// message in the thread finds the session closed and the agent's memory saved.
async fn run_turn(
    turns: Turns,
    req: TurnRequest,
    queued_events: Vec<EventEnvelope>,
    close_limit: Duration,
) {
    let storage = &turns.storage;
    let hub = &storage.hub;
    let space_id = req.space_id.clone();
    let thread_id = req.thread_id.clone();
    let run_id = req.run_id.clone();
    let ran_an_action = req.ran_an_action.clone();

    for event in queued_events {
        hub.publish(event);
    }
    // What changed before this run is not its work.
    let _ = note_changed_tasks(&turns, &space_id).await;

    let (tx, mut rx) = mpsc::channel::<RuntimeEvent>(64);
    let runtime = turns.runtime.clone();
    tokio::spawn(async move {
        runtime.run_turn(req, tx).await;
    });

    let mut finished = None;
    let mut close_deadline = None;
    // The tool calls that can change a task.
    let mut task_calls = HashSet::new();
    let mut open_calls = HashSet::new();
    let mut offer: Option<BoxFuture<'static, ()>> = None;
    loop {
        // What the agent did before it took a message comes first in the chat.
        let ev = tokio::select! {
            biased;
            ev = next_event(&mut rx, close_deadline, &run_id) => ev,
            () = async { offer.as_mut().expect("there is one").await }, if offer.is_some() => {
                offer = None;
                continue;
            }
        };
        let Some(ev) = ev else { break };
        match ev {
            RuntimeEvent::RunStarted => {
                match storage.record_run_started(&space_id, &thread_id, &run_id) {
                    Ok(Some(env)) => hub.publish(env),
                    Ok(None) => {}
                    Err(err) => {
                        error!(error = %err, run_id = %run_id, "failed to persist run.started")
                    }
                }
            }
            RuntimeEvent::MessageCreated { message_id, text } => {
                match storage.record_assistant_message_created(
                    &space_id,
                    &thread_id,
                    &run_id,
                    &message_id,
                    &text,
                ) {
                    Ok(env) => hub.publish(env),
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
                    Ok(env) => hub.publish(env),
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
                    Ok(env) => hub.publish(env),
                    Err(err) => {
                        error!(error = %err, run_id = %run_id, "failed to persist message.completed")
                    }
                }
            }
            RuntimeEvent::ToolStarted {
                tool_call_id,
                name,
                input,
            } => {
                open_calls.insert(tool_call_id.clone());
                if input.to_string().contains("tasks") {
                    task_calls.insert(tool_call_id.clone());
                }
                let data = json!({
                    "tool_call_id": tool_call_id,
                    "name": name,
                    "input": input
                });
                match storage.record_simple_event(
                    &space_id,
                    &thread_id,
                    Some(&run_id),
                    "tool.started",
                    &data,
                ) {
                    Ok(env) => hub.publish(env),
                    Err(err) => {
                        error!(error = %err, run_id = %run_id, "failed to persist tool.started")
                    }
                }
            }
            RuntimeEvent::ToolFinished {
                tool_call_id,
                is_error,
                output,
                images,
            } => {
                let images: Vec<ToolImage> = images
                    .iter()
                    .filter_map(|image| keep_tool_image(&turns.data_dir, &thread_id, image))
                    .collect();
                let mut data = json!({
                    "tool_call_id": tool_call_id,
                    "is_error": is_error,
                    "output": output
                });
                if !images.is_empty() {
                    data["images"] = json!(images);
                }
                match storage.record_simple_event(
                    &space_id,
                    &thread_id,
                    Some(&run_id),
                    "tool.finished",
                    &data,
                ) {
                    Ok(env) => hub.publish(env),
                    Err(err) => {
                        error!(error = %err, run_id = %run_id, "failed to persist tool.finished")
                    }
                }
                if task_calls.remove(&tool_call_id) {
                    // Not awaited: the reply goes on while a slow disk is read.
                    drop(note_changed_tasks(&turns, &space_id));
                }
                open_calls.remove(&tool_call_id);
                if open_calls.is_empty() && offer.is_none() {
                    let (space_id, thread_id) = (space_id.clone(), thread_id.clone());
                    let offered = turns
                        .clone()
                        .offer_queue(space_id, thread_id, run_id.clone());
                    offer = Some(offered.boxed());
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
                    Ok(env) => hub.publish(env),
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
            RuntimeEvent::LimitsRead {
                provider,
                account_alias,
                windows,
            } => {
                if let Err(err) = storage.save_limits(&provider, &account_alias, &windows) {
                    error!(error = %err, run_id = %run_id, "failed to save the limits of an account");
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
    // The runtime has returned, so an offer has its answer, which must not be missed: the end of the
    // run sends what still waits. So this comes before it, and outside the budget of Tokio, which
    // can hold back an answer that is there. Without an answer the messages go on waiting.
    offer.and_then(|offer| tokio::task::unconstrained(offer).now_or_never());

    let (outcome, run_error) = finished.unwrap_or_else(|| {
        let err = RunError {
            code: "runtime_stopped".to_string(),
            message: "Runtime ended without emitting a terminal event".to_string(),
        };
        (RunOutcome::Failed, Some(err))
    });
    let run_error = if outcome != RunOutcome::Succeeded && ran_an_action.load(Ordering::Relaxed) {
        Some(RunError::after_an_action(run_error))
    } else {
        run_error
    };
    // All its tool calls are saved by now, and it still counts as active.
    let _ = note_changed_tasks(&turns, &space_id).await;
    match storage.record_run_finished(&space_id, &thread_id, &run_id, outcome, run_error) {
        Ok(Some(env)) => hub.publish(env),
        Ok(None) => {}
        Err(err) => {
            error!(error = %err, run_id = %run_id, "failed to persist run.finished")
        }
    }

    let after_turn = turns.hooks.after_turn;
    let finished = FinishedTurn {
        space_id,
        thread_id,
        run_id,
        outcome,
    };
    after_turn(turns, finished).await;
}

fn note_changed_tasks(turns: &Turns, space_id: &SpaceId) -> JoinHandle<()> {
    let (turns, space_id) = (turns.clone(), space_id.clone());
    tokio::task::spawn_blocking(move || {
        let done = note_tasks_of_space(&turns.storage, &space_id);
        turns.tasks_done(&space_id, &done);
    })
}

/// The next event, or `None` once the runtime returns or misses its deadline to close.
async fn next_event(
    rx: &mut mpsc::Receiver<RuntimeEvent>,
    close_deadline: Option<Instant>,
    run_id: &RunId,
) -> Option<RuntimeEvent> {
    let Some(deadline) = close_deadline else {
        return rx.recv().await;
    };
    match tokio::time::timeout_at(deadline, rx.recv()).await {
        Ok(event) => event,
        Err(_) => {
            warn!(
                %run_id,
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
    use crate::types::RunState;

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

        async fn cancel(&self, _run_id: &RunId) {}
    }

    #[tokio::test]
    async fn run_ends_with_its_first_outcome_when_the_runtime_never_returns() {
        let tmp = TempDir::new().unwrap();
        let storage = Storage::open(&tmp.path().join("polvo.sqlite3")).unwrap();
        let dir = tmp.path().to_string_lossy().to_string();
        let (space, thread_id) = storage.upsert_dev_space("dev", &dir, &dir).unwrap();
        let sent = storage
            .enqueue_send(
                &space.id,
                "owner",
                &"q1".into(),
                &thread_id,
                "hello",
                "hash",
            )
            .unwrap();

        let hooks = TurnHooks {
            after_turn: |_, _| Box::pin(async {}),
            delegate: |_, _| anyhow::bail!("this test has no teammates"),
            start_workflow: |_, _| anyhow::bail!("this test has no workflows"),
            tasks_done: |_, _, _| {},
        };
        tokio::spawn(run_turn(
            Turns::new(storage.clone(), Arc::new(NeverReturns), hooks, dir.into()),
            TurnRequest {
                space_id: space.id.clone(),
                thread_id: thread_id.clone(),
                run_id: sent.ack.run_id,
                ..Default::default()
            },
            sent.events,
            Duration::from_millis(20),
        ));

        let status = || {
            let snapshot = storage.get_thread_snapshot(&space.id, &thread_id).unwrap();
            snapshot.runs[0].status
        };
        for _ in 0..200 {
            if status() != RunState::Queued {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(status(), RunState::Succeeded);
    }
}
