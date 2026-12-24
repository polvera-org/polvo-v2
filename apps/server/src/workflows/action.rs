//! An action of an extension as a step of a workflow.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use sandcrab_workflow::{StepContext, StepDef, StepError, StepOutcome, StepType};
use serde::Deserialize;
use serde_json::{Value, json};

use super::origin_of;
use crate::extensions::{ActionCall, ActionOutcome, action_slot, run_action, saved_connection};
use crate::spaces::schema::load_and_validate_space;
use crate::storage::{SecretStore, Storage};
use crate::types::{ActionName, ExtensionId};

/// Every action as one step type. The step's output is the JSON that the action answered.
///
/// An action may post or pay, so a step never runs one a second time by itself: `retry` is
/// refused, and a try that a restart cut off fails. Only Retry on the card runs it again.
pub(super) struct Action {
    pub storage: Storage,
    pub secrets: SecretStore,
    pub data_dir: PathBuf,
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

pub(super) fn not_connected(extension: &ExtensionId) -> String {
    format!(
        "the extension {extension} is not connected in this space. The owner connects it in the settings"
    )
}

impl Action {
    async fn act(&self, ctx: &StepContext) -> Result<StepOutcome> {
        let (name, input) = action_of(&ctx.step).map_err(anyhow::Error::msg)?;
        let storage = &self.storage;
        let (space_id, _) = origin_of(storage, ctx.origin.as_deref())?
            .context("the chat that started this run was deleted")?;
        let space = storage.get_space(&space_id)?.context("space not found")?;
        let network = load_and_validate_space(space.root_path.as_ref(), &space_id)?
            .space_yaml
            .network;
        let connection = saved_connection(storage, &self.secrets, &space_id, &name.extension)
            .map_err(anyhow::Error::msg)?
            .with_context(|| not_connected(&name.extension))?;
        let results = ctx.outputs.iter();
        let call = ActionCall {
            // What the step's file says, or else what the run was started with.
            input: input.unwrap_or_else(|| ctx.input.clone()),
            // No event starts a run yet.
            event: Value::Null,
            results: results
                .map(|(step, output)| (step.to_string(), output.clone()))
                .collect(),
            settings: json!(connection.settings),
            credentials: connection.credentials,
        };
        // At most two actions run at once: this step waits here, not yet started.
        let slot = action_slot().await;
        // Written down last, with nothing that can fail between it and the start of the action.
        // The engine calls this again with the same key after a restart, and when it could not
        // save how the step ended.
        if !storage.start_action_step(&ctx.key())? {
            bail!(
                "Polvo stopped while {name} ran, or before its end was saved. It may already have \
                 had its effect, so it was not run again. Check, then use Retry to run it again"
            );
        }
        Ok(
            match run_action(&self.data_dir, network, &name, &call, slot).await? {
                ActionOutcome::Done(answer) => StepOutcome::Done(answer.to_string()),
                // As for `condition`: the steps that depend on this one are skipped too.
                ActionOutcome::Skipped(why) => StepOutcome::Skip(why),
            },
        )
    }
}

#[async_trait]
impl StepType for Action {
    fn check(&self, step: &StepDef) -> Result<(), String> {
        action_of(step).map(|_| ())
    }

    /// Dropping this stops the action's program and its sandbox, so `cancel` has nothing to do.
    async fn run(&self, ctx: StepContext) -> Result<StepOutcome, StepError> {
        let outcome = self.act(&ctx).await;
        outcome.map_err(|e| StepError::new(format!("{e:#}")))
    }
}
