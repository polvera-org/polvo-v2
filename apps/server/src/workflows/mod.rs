//! Workflows: several steps for teammates as one unit of work, run by Sandcrab's engine.
//!
//! Polvo brings four things to the engine: the `agent_turn` step, which is a teammate's turn;
//! the `action` step, which runs an action of an extension that the space connected;
//! the `run_workflow` tool that starts a run of a saved workflow; and the one message that tells the chat that
//! started a run how it ended. The engine keeps its runs in two tables of its own in Polvo's
//! database, `workflow_runs` and `workflow_steps`, and only the engine writes them. A step's turn
//! is found by the step's key, and a run belongs to the chat in its `origin`.

mod action;
mod agent_turn;
mod end;
mod event_rules;
mod runs;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, anyhow, bail};
use futures_util::FutureExt;
use sandcrab_workflow::{
    Condition, Engine, RunFilter, RunId, RunRecord, RunState, SqliteStore, StepDef, StepId,
    StepRecord, StepState, StepType, Workflow, WorkflowError, WorkflowStore,
};

use crate::delegation::{self, check_targets};
use crate::message_queue;
use crate::runtime::team_tools::WorkflowCall;
use crate::spaces::fs::{SpaceFsError, read_file};
use crate::storage::{DATABASE_FILE, SecretStore, Storage};
use crate::turns::{TurnHooks, Turns};
use crate::types::{AgentId, EventEnvelope, SpaceId, ThreadId, WorkflowName};
use action::{Action, action_of, connection_for};
use agent_turn::{AgentTurn, AgentTurnWith};

pub use end::{END_PROMPT, deliver_ends};
pub use event_rules::{ApprovedWorkflow, NotApproved, approved_workflow, review};
pub use runs::{run_of, runs_of};

/// A teammate's turn as a step: `with: { agent, task, artifact? }`.
pub const AGENT_TURN: &str = "agent_turn";
/// An action of an extension as a step: `with: { action, input? }`.
pub const ACTION: &str = "action";
/// The engine's own step, under the name that the engine gives it.
const CONDITION: &str = "condition";

/// What delegation and workflows do when a turn ends, and when an agent asks for a teammate or
/// a workflow during its turn.
pub const TURN_HOOKS: TurnHooks = TurnHooks {
    after_turn: |turns, turn| {
        Box::pin(async move {
            // The owner's words go first: they may change what the agent does with a result.
            message_queue::deliver_to(&turns, &turn.space_id, &turn.thread_id);
            // The turn was a teammate's, whose result is now owed, or a parent's that is now free.
            delegation::deliver_results(&turns, &turn.space_id);
            // A run that ended while this chat was busy can be told now.
            deliver_ends(&turns, Some(&turn.thread_id));
        })
    },
    delegate: delegation::delegate,
    start_workflow: start,
};

/// What stands before the end of a step's result that was too long for a task or for the
/// message at the end of a run. A step can be an action, which has no chat to read it in.
const START_OMITTED: &str = "[Start omitted: this is the end of a longer result.]\n…";

/// Why a step skipped itself: an action said so, or a condition was false. None for a step
/// that was skipped only because a step before it was. The first line, cut to fit.
fn skip_reason(run: &RunRecord, def: &StepDef, step: &StepRecord) -> Option<String> {
    let skipped = |id: &StepId| run.step(id).is_some_and(|s| s.state == StepState::Skipped);
    if step.state != StepState::Skipped || def.depends_on.iter().any(skipped) {
        return None;
    }
    let reason = step.output.as_deref().map(str::trim).unwrap_or_default();
    (!reason.is_empty()).then(|| delegation::title_of(reason))
}

/// Where v0.1.14 and v0.1.15 kept the runs.
const OLD_STORE_FILE: &str = "workflows.sqlite3";
const MAX_WORKFLOW_BYTES: usize = 64 * 1024;

/// Builds the engine of a server and shows `turns` the way to it. The engine lives as long as
/// what this returns.
pub fn open(turns: &Turns, data_dir: &Path) -> Result<Arc<Engine>> {
    let file = data_dir.join(DATABASE_FILE);
    let store = SqliteStore::open(&file)
        .with_context(|| format!("failed to open the workflow runs in {}", file.display()))?;
    let old = data_dir.join(OLD_STORE_FILE);
    if old.exists() {
        move_runs(&old, &store).with_context(|| {
            format!(
                "failed to move the workflow runs out of {}. If the file is damaged, move it \
                 away and start again: the workflow runs in it are lost, the chats are not",
                old.display()
            )
        })?;
    }
    let step = AgentTurn::new(turns.clone());
    let action = Action::new(turns.storage.clone(), data_dir)?;
    let on_change = {
        let turns = turns.clone();
        Arc::new(move |run: &RunRecord| changed(&turns, run))
    };
    let engine = Engine::new(Arc::new(store))
        .step_type(AGENT_TURN, Arc::new(step))
        .step_type(ACTION, Arc::new(action))
        .on_change(on_change);
    let engine = Arc::new(engine);
    if !turns.set_workflows(&engine) {
        bail!("this server already has a workflow engine");
    }
    Ok(engine)
}

/// Call once when the server starts, after the runs of the last process were ended: tells the
/// chats about the runs that ended unheard, and takes up the runs that were going.
pub async fn resume(turns: &Turns) -> Result<()> {
    let Some(engine) = turns.workflows() else {
        return Ok(());
    };
    deliver_ends(turns, None);
    let recovered = engine.recover().await;
    recovered.context("failed to take up the workflow runs")
}

/// Moves the runs of an older Polvo into its database, oldest first as they were made, then
/// deletes their file. After a crash in between it starts again: a run is saved over itself.
fn move_runs(old: &Path, store: &SqliteStore) -> Result<()> {
    let runs = SqliteStore::open(old)?.list(&RunFilter::default())?;
    for run in runs.iter().rev() {
        store.save(run)?;
    }
    std::fs::remove_file(old)?;
    Ok(())
}

/// The chat that started a run and its space, or `None` when the chat is gone.
pub(super) fn origin_of(
    storage: &Storage,
    origin: Option<&str>,
) -> Result<Option<(SpaceId, ThreadId)>> {
    let Some(thread_id) = origin.map(ThreadId::from) else {
        return Ok(None);
    };
    let space_id = storage.space_of_thread(&thread_id)?;
    Ok(space_id.map(|space_id| (space_id, thread_id)))
}

/// After every saved change of a run: the open pages load their cards again, and a run that
/// has ended is told to its chat.
fn changed(turns: &Turns, run: &RunRecord) {
    let storage = &turns.storage;
    if let Ok(Some((space_id, _))) = origin_of(storage, run.origin.as_deref()) {
        let event = EventEnvelope::change(&space_id, "workflows.changed");
        storage.hub.publish(event);
    }
    // Also when the chat is gone: the run is then marked as told, and not looked at again.
    if let (true, Some(origin)) = (run.state != RunState::Running, &run.origin) {
        deliver_ends(turns, Some(&ThreadId::from(origin.as_str())));
    }
}

/// What `run_workflow` does: reads the saved workflow, checks who asks whom, then starts the run.
fn start(turns: &Turns, call: WorkflowCall<'_>) -> Result<RunId> {
    let engine = turns.workflows();
    let engine = engine.context("this server runs no workflows")?;
    let storage = &turns.storage;
    let space = storage
        .get_space(call.space_id)?
        .context("space not found")?;
    let root = Path::new(&space.root_path);
    let name = call.name.parse().map_err(anyhow::Error::msg)?;
    let workflow = saved_workflow(&space.id, root, &name)?.read()?;
    // A step's turn starts no workflow: one that started itself would never end.
    if storage.is_given_chat(&space.id, call.thread_id)? {
        bail!("a chat that was given a task cannot start a workflow");
    }
    // Asked here so that the run is refused whole. An action is asked for again when its step runs.
    let targets = check_steps(turns, &space.id, &workflow)?;
    let targets: Vec<&AgentId> = targets.iter().collect();
    check_targets(root, &space.id, call.caller, &targets)?;
    // Every step reads it, so it is no larger than the file, which holds the steps' own inputs.
    if call.input.to_string().len() > MAX_WORKFLOW_BYTES {
        bail!("the input of a run is larger than 64 KiB");
    }
    let origin = Some(call.thread_id.to_string());
    // The tool is not async. `start` checks, saves and returns without waiting for anything.
    let started = engine
        .start(workflow, call.input.clone(), origin)
        .now_or_never();
    Ok(started.context("the engine did not start the run at once")??)
}

/// The one rule for whether the steps of a workflow can run in the space now, for `run_workflow`
/// and for the owner's review: every step has a type that `open` gave the engine and settings
/// that the type takes, and every action is connected. Returns the agents that the steps name;
/// who may ask them is for the caller. An action is no teammate: every agent of a space may use
/// what the space connected.
fn check_steps(turns: &Turns, space_id: &SpaceId, workflow: &Workflow) -> Result<Vec<AgentId>> {
    let data_dir = turns.data_dir();
    let mut agents = Vec::new();
    for step in &workflow.steps {
        let bad = |message| WorkflowError::BadStep {
            step: step.id.clone(),
            message,
        };
        match step.kind.as_str() {
            AGENT_TURN => agents.push(AgentTurnWith::read(step).map_err(bad)?.agent),
            ACTION => {
                let (name, _) = action_of(step).map_err(bad)?;
                let secrets = SecretStore::open_or_create(data_dir)?;
                connection_for(&turns.storage, &secrets, data_dir, space_id, &name)
                    .map_err(|e| bad(format!("{e:#}")))?;
            }
            CONDITION => Condition.check(step).map_err(bad)?,
            kind => bail!(WorkflowError::UnknownStepType {
                step: step.id.clone(),
                kind: kind.to_string(),
            }),
        }
    }
    Ok(agents)
}

/// The file of a workflow, as one read found it.
struct SavedWorkflow {
    name: WorkflowName,
    text: String,
    /// Of the exact bytes of the file.
    sha256: String,
}

impl SavedWorkflow {
    fn read(&self) -> Result<Workflow> {
        let mut workflow = Workflow::from_yaml(&self.text)?;
        workflow.name = self.name.to_string();
        Ok(workflow)
    }
}

/// Reads `workflows/<name>.yaml` of a space: the only way a workflow comes in.
fn saved_workflow(space_id: &SpaceId, root: &Path, name: &WorkflowName) -> Result<SavedWorkflow> {
    // Agents write this folder. As for the Files tab: no link out of it, a regular file only,
    // and not a large one.
    let file = format!("{name}.yaml");
    let read =
        read_file(space_id, root, &HashMap::new(), "workflows", &file).map_err(|e| match e {
            SpaceFsError::Io(e) => anyhow!("failed to read workflows/{file}: {e}"),
            _ => anyhow!("there is no file workflows/{file}"),
        })?;
    let text = read
        .text
        .with_context(|| format!("workflows/{file} is not text, or is larger than 2 MiB"))?;
    // A workflow is a page of text. A large one of odd shape keeps the parser busy for long.
    if text.len() > MAX_WORKFLOW_BYTES {
        bail!("workflows/{file} is larger than 64 KiB");
    }
    Ok(SavedWorkflow {
        name: name.clone(),
        text,
        sha256: read.revision,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use sandcrab_workflow::{StepContext, StepDef, StepId, StepRecord, StepState};
    use serde_json::{Value, json};

    use super::agent_turn::task_of;
    use super::end::end_text;
    use super::*;

    const BUILD_REVIEW: &str = include_str!("../../../../docs/workflows/build-review.yaml");

    fn context(input: Value, outputs: &[(&str, &str)]) -> StepContext {
        let workflow = Workflow::from_yaml(BUILD_REVIEW).unwrap();
        StepContext {
            run_id: RunId::new("r1"),
            step: workflow.steps[1].clone(),
            attempt: 2,
            input,
            origin: None,
            outputs: outputs
                .iter()
                .map(|(step, output)| (StepId::new(*step), output.to_string()))
                .collect::<BTreeMap<_, _>>(),
        }
    }

    #[test]
    fn the_example_in_the_docs_is_a_workflow_the_engine_takes() {
        let workflow = Workflow::from_yaml(BUILD_REVIEW).unwrap();
        let kinds: Vec<&str> = workflow.steps.iter().map(|s| s.kind.as_str()).collect();
        assert_eq!(kinds, [AGENT_TURN, AGENT_TURN, "condition", AGENT_TURN]);
        for step in workflow.steps.iter().filter(|s| s.kind == AGENT_TURN) {
            AgentTurnWith::read(step).unwrap();
        }
    }

    #[test]
    fn a_step_needs_an_agent_and_a_task_and_nothing_else() {
        let step = |with| StepDef {
            with,
            ..context(Value::Null, &[]).step
        };
        let refused = |with| AgentTurnWith::read(&step(with)).err().unwrap();
        assert!(refused(json!({ "agent": "ada" })).contains("task"));
        assert!(refused(json!({ "agent": "ada", "task": " " })).contains("empty"));
        assert!(refused(json!({ "agent": "ada", "task": "x", "model": "y" })).contains("model"));
        assert!(
            AgentTurnWith::read(&step(
                json!({ "agent": "ada", "task": "x", "artifact": "a" })
            ))
            .is_ok()
        );
    }

    #[test]
    fn the_teammate_reads_the_task_the_input_and_what_came_before() {
        let ctx = context(json!("PR 12"), &[("build", "Built it.\n"), ("check", " ")]);
        assert_eq!(
            task_of(" Review it. ", &ctx),
            "Review it.\n\nInput:\nPR 12\n\nResult of build:\nBuilt it."
        );
        let ctx = context(json!({ "pr": 12 }), &[]);
        assert_eq!(
            task_of("Review it.", &ctx),
            "Review it.\n\nInput:\n{\n  \"pr\": 12\n}"
        );
        assert_eq!(
            task_of("Review it.", &context(Value::Null, &[])),
            "Review it."
        );
    }

    #[test]
    fn the_key_the_app_builds_is_the_key_the_step_gets() {
        let ctx = context(Value::Null, &[]);
        assert_eq!(
            ctx.key(),
            format!("{}:{}:{}", ctx.run_id, ctx.step.id, ctx.attempt)
        );
    }

    #[test]
    fn the_end_of_a_long_answer_of_an_action_does_not_send_the_reader_to_a_chat() {
        let yaml = "steps:\n  - id: post\n    type: action\n    with: { action: echo.say }\n";
        let mut workflow = Workflow::from_yaml(yaml).unwrap();
        workflow.name = "post".into();
        let run = RunRecord {
            id: RunId::new("r1"),
            steps: vec![StepRecord {
                id: workflow.steps[0].id.clone(),
                state: StepState::Done,
                attempt: 1,
                output: Some("word ".repeat(4_000)),
                error: None,
                started_at: None,
                finished_at: None,
            }],
            workflow,
            input: Value::Null,
            origin: None,
            state: RunState::Done,
            created_at: String::new(),
            finished_at: None,
            acknowledged: false,
        };
        let text = end_text(&run);
        let start = "Workflow post: done\n\n- post: done\n\nResult of post:\n\
                     [Start omitted: this is the end of a longer result.]\n…";
        assert!(text.starts_with(start), "{text}");
        assert!(!text.contains("chat"), "{text}");
    }

    #[test]
    fn the_end_names_each_step_the_failure_and_what_the_last_done_steps_said() {
        let mut workflow = Workflow::from_yaml(BUILD_REVIEW).unwrap();
        workflow.name = "build-review".into();
        let state = |state, output: Option<&str>, error: Option<&str>| {
            (state, output.map(String::from), error.map(String::from))
        };
        let run = |states: [(StepState, Option<String>, Option<String>); 4], run_state| RunRecord {
            id: RunId::new("r1"),
            steps: workflow
                .steps
                .iter()
                .zip(states)
                .map(|(def, (state, output, error))| StepRecord {
                    id: def.id.clone(),
                    state,
                    attempt: 1,
                    output,
                    error,
                    started_at: None,
                    finished_at: None,
                })
                .collect(),
            workflow: workflow.clone(),
            input: Value::Null,
            origin: None,
            state: run_state,
            created_at: String::new(),
            finished_at: None,
            acknowledged: false,
        };
        // The review approved: the condition and the fix were skipped, so the review said the last word.
        let approved = run(
            [
                state(StepState::Done, Some("Built."), None),
                state(StepState::Done, Some("VERDICT: APPROVE"), None),
                state(StepState::Skipped, None, None),
                state(StepState::Skipped, None, None),
            ],
            RunState::Done,
        );
        assert_eq!(
            end_text(&approved),
            "Workflow build-review: done\n\n- build: done\n- review: done\n- changes-wanted: skipped\n- fix: skipped\n\nResult of review:\nVERDICT: APPROVE"
        );
        // The review failed: the chat reads why, and what the build before it said.
        let failed = run(
            [
                state(StepState::Done, Some("Built."), None),
                state(
                    StepState::Failed,
                    None,
                    Some("failed: Error (no_account): No account"),
                ),
                state(StepState::Waiting, None, None),
                state(StepState::Waiting, None, None),
            ],
            RunState::Failed,
        );
        let text = end_text(&failed);
        assert!(
            text.starts_with("Workflow build-review: failed\n\n- build: done\n- review: failed\n"),
            "{text}"
        );
        assert!(
            text.ends_with(
                "Result of build:\nBuilt.\n\nreview failed:\nfailed: Error (no_account): No account"
            ),
            "{text}"
        );
    }
}
