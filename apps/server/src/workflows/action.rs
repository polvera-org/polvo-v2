//! An action of an extension as a step of a workflow.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, anyhow};
use async_trait::async_trait;
use sandcrab_workflow::{StepContext, StepDef, StepError, StepOutcome, StepType};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::watch;

use super::{is_event_run, origin_of};
use crate::extensions::{
    ActionCall, ActionOutcome, Connection, run_action, runnable_action, saved_connection,
};
use crate::spaces::schema::load_and_validate_space;
use crate::storage::{SecretStore, Storage};
use crate::types::{ActionName, SpaceId};

/// Every action as one step type. The step's output is the JSON that the action answered.
///
/// An action may post or pay, so a step never runs one a second time by itself: `retry` is
/// refused, and a try that a restart cut off fails. Only Retry on the card runs it again.
#[derive(Clone)]
pub(super) struct Action {
    storage: Storage,
    secrets: SecretStore,
    data_dir: PathBuf,
    /// How to stop each try that is at work, by the step's key. A try is a task of its own:
    /// it ends when its sandbox is gone, and then the other end of this closes.
    at_work: Arc<Mutex<HashMap<String, watch::Sender<bool>>>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct With {
    action: String,
    input: Option<Value>,
}

/// The action that a step names, and the input that its file gives it.
pub(super) fn action_of(step: &StepDef) -> Result<(ActionName, Option<Value>), String> {
    let with: With = serde_json::from_value(step.with.clone()).map_err(|e| e.to_string())?;
    if step.retry > 0 {
        return Err(
            "an action step takes no `retry`: a failed action may already have had its effect. \
             Retry on the card runs it again"
                .into(),
        );
    }
    Ok((with.action.parse()?, with.input))
}

/// What the space saved to connect the extension of `name`, if the action can run with it now.
/// One rule for the start of a run, which is then refused whole, and for the step when its turn
/// comes: the extension is connected, its connection is readable and has every credential, and
/// the extension has the action.
pub(super) fn connection_for(
    storage: &Storage,
    secrets: &SecretStore,
    data_dir: &Path,
    space_id: &SpaceId,
    name: &ActionName,
) -> Result<Connection> {
    let connection = saved_connection(storage, secrets, space_id, &name.extension)
        .map_err(anyhow::Error::msg)?
        .with_context(|| {
            format!(
                "the extension {} is not connected in this space. The owner connects it in the settings",
                name.extension
            )
        })?;
    runnable_action(data_dir, name, &connection.credentials)?;
    Ok(connection)
}

impl Action {
    pub fn new(storage: Storage, data_dir: &Path) -> Result<Self> {
        Ok(Self {
            storage,
            secrets: SecretStore::open_or_create(data_dir)?,
            data_dir: data_dir.to_path_buf(),
            at_work: Arc::default(),
        })
    }

    async fn act(
        &self,
        ctx: &StepContext,
        stopped: impl Future<Output = ()>,
    ) -> Result<StepOutcome> {
        let (name, input) = action_of(&ctx.step).map_err(anyhow::Error::msg)?;
        let storage = &self.storage;
        // The engine calls this again with the same key after a restart, and when it could not
        // save how the step ended. The mark is looked at before anything else, so such a try
        // says this whatever else is wrong, and waits for no place and no sandbox.
        let cut_off = || {
            anyhow!(
                "Polvo stopped while {name} ran, or before its end was saved. It may already \
                 have had its effect, so it was not run again. Check, then use Retry to run \
                 it again"
            )
        };
        if storage.action_step_started(&ctx.key())? {
            return Err(cut_off());
        }
        let (space_id, _) = origin_of(storage, ctx.origin.as_deref())?
            .context("the chat that started this run was deleted")?;
        let space = storage.get_space(&space_id)?.context("space not found")?;
        let network = load_and_validate_space(space.root_path.as_ref(), &space_id)?
            .space_yaml
            .network;
        let connection = connection_for(storage, &self.secrets, &self.data_dir, &space_id, &name)?;
        let results = ctx.outputs.iter();
        let call = ActionCall {
            // Only what the step's file says. What the run was started with is never the
            // input: it would take the place of a result of a step before.
            input: input.unwrap_or_default(),
            event: match is_event_run(ctx.origin.as_deref()) {
                true => ctx.input.clone(),
                false => Value::Null,
            },
            results: results
                .map(|(step, output)| (step.to_string(), output.clone()))
                .collect(),
            settings: json!(connection.settings),
            credentials: connection.credentials,
        };
        // Written down when the sandbox is up and the program starts next: a restart before
        // that leaves no mark, and the step runs.
        let started = || match storage.start_action_step(&ctx.key())? {
            true => Ok(()),
            false => Err(cut_off()),
        };
        let ran = run_action(&self.data_dir, network, &name, &call, started, stopped);
        Ok(match ran.await? {
            ActionOutcome::Done(answer) => StepOutcome::Done(answer.to_string()),
            // As for `condition`: the steps that depend on this one are skipped too.
            ActionOutcome::Skipped(why) => StepOutcome::Skip(why),
        })
    }

    fn at_work(&self) -> std::sync::MutexGuard<'_, HashMap<String, watch::Sender<bool>>> {
        self.at_work.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[async_trait]
impl StepType for Action {
    fn check(&self, step: &StepDef) -> Result<(), String> {
        action_of(step).map(|_| ())
    }

    /// The try is a task of its own, because the engine stops a step by dropping this, and a
    /// dropped sandbox is gone only a moment later. `cancel` stops the task and waits for it.
    async fn run(&self, ctx: StepContext) -> Result<StepOutcome, StepError> {
        let (stop, mut stopped) = watch::channel(false);
        let key = ctx.key();
        self.at_work().insert(key.clone(), stop.clone());
        let action = self.clone();
        let ours = stop.clone();
        let task = tokio::spawn(async move {
            // Also when the action panics. A later try of the same step may be there already.
            let _ended = OnDrop(|| {
                let mut at_work = action.at_work();
                if at_work
                    .get(&key)
                    .is_some_and(|stop| stop.same_channel(&ours))
                {
                    at_work.remove(&key);
                }
            });
            let stopped = async {
                // The other end is in `at_work` until this task ends, so it is not gone.
                let _ = stopped.wait_for(|stop| *stop).await;
            };
            action.act(&ctx, stopped).await
        });
        // Whoever drops this without `cancel` stops the try too. After its end this tells nobody.
        let _dropped = OnDrop(|| {
            stop.send_replace(true);
        });
        let outcome = task.await.map_err(anyhow::Error::from).flatten();
        outcome.map_err(|e| StepError::new(format!("{e:#}")))
    }

    /// Returns when the step's action and its sandbox are gone, so the engine's `cancel` does
    /// too: a retry of the step must not start the action beside the one that still runs.
    /// Nothing at work is fine: the try has ended.
    async fn cancel(&self, ctx: StepContext) {
        let stop = self.at_work().get(&ctx.key()).cloned();
        if let Some(stop) = stop {
            let _ = stop.send(true);
            stop.closed().await;
        }
    }
}

/// Calls `0` when it is dropped: at the end, and also when a panic or a drop ends the work early.
struct OnDrop<F: FnMut()>(F);

impl<F: FnMut()> Drop for OnDrop<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}
