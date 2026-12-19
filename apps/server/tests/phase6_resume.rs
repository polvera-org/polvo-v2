use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use polvo::events::EventHub;
use polvo::plans::{dispatch_plan, drain_parent_resumes, install_plan_runtime};
use polvo::runtime::{Runtime, ScriptedRuntime};
use polvo::spaces::create_agent::create_specialist_agent;
use polvo::spaces::schema::{bootstrap_space, load_and_validate_space};
use polvo::storage::{Storage, payload_hash};
use polvo::types::{
    CreateAgentRequest, DispatchPlanRequest, InlinePlanNode, PlanRunSnapshot, RunOutcome,
};
use serde_json::json;
use tempfile::TempDir;

struct Fixture {
    _tmp: TempDir,
    space_dir: PathBuf,
    storage: Storage,
    space_id: String,
    parent_thread_id: String,
    hub: EventHub,
    runtime: Arc<dyn Runtime>,
}

impl Fixture {
    fn new(delay_ms: u64) -> Self {
        let tmp = TempDir::new().unwrap();
        let space_dir = tmp.path().join("space");
        bootstrap_space(&space_dir, "Phase 6 Resume").unwrap();
        let loaded = load_and_validate_space(&space_dir, "pending").unwrap();
        let data_dir = tmp.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let storage = Storage::open(&data_dir.join("polvo.sqlite3")).unwrap();
        let (rec, _) = storage
            .register_or_open_space(
                &space_dir.to_string_lossy(),
                &loaded.space_yaml.id,
                &loaded.space_yaml.title,
                &loaded.space_yaml.main_agent,
                &loaded.space_yaml.default_model,
            )
            .unwrap();
        let parent = storage
            .create_thread(&rec.id, "polvo", "Parent conversation")
            .unwrap();
        let hub = EventHub::new();
        let runtime: Arc<dyn Runtime> = Arc::new(ScriptedRuntime::new(delay_ms));
        install_plan_runtime(runtime.clone(), hub.clone());
        create_specialist_agent(
            &space_dir,
            &rec.id,
            "polvo",
            &CreateAgentRequest {
                id: Some("ada".to_string()),
                name: "Ada".to_string(),
                purpose: Some("Ada".to_string()),
                ..Default::default()
            },
            Some(&storage),
        )
        .unwrap();
        Self {
            _tmp: tmp,
            space_dir,
            storage,
            space_id: rec.id,
            parent_thread_id: parent.id,
            hub,
            runtime,
        }
    }

    fn dispatch(&self, operation_id: &str) -> PlanRunSnapshot {
        dispatch_plan(
            &self.storage,
            &self.hub,
            self.runtime.clone(),
            &self.space_id,
            &self.space_dir,
            "polvo",
            &DispatchPlanRequest {
                operation_id: operation_id.to_string(),
                parent_thread_id: Some(self.parent_thread_id.clone()),
                parent_run_id: None,
                dispatcher_agent_id: None,
                source_path: None,
                source: None,
                nodes: Some(vec![InlinePlanNode {
                    id: "solo".to_string(),
                    phase: "build".to_string(),
                    agent: "ada".to_string(),
                    title: "Finish me".to_string(),
                    depends_on: vec![],
                    detail: Some("Finish me".to_string()),
                    artifact: None,
                }]),
                goal: Some("Resume parent".to_string()),
                title: Some("Resume parent".to_string()),
            },
        )
        .unwrap()
    }

    fn snapshot(&self, plan_run_id: &str) -> PlanRunSnapshot {
        self.storage
            .store()
            .get_plan_run(&self.space_id, plan_run_id)
            .unwrap()
            .unwrap()
    }

    fn parent_texts(&self) -> Vec<String> {
        self.storage
            .get_thread_snapshot(&self.space_id, &self.parent_thread_id)
            .unwrap()
            .messages
            .into_iter()
            .map(|m| m.text)
            .collect()
    }

    fn resume_prompts(&self) -> Vec<String> {
        self.parent_texts()
            .into_iter()
            .filter(|text| text.contains("A delegated plan step finished."))
            .collect()
    }
}

async fn wait_until<F>(timeout: Duration, mut pred: F)
where
    F: FnMut() -> bool,
{
    let start = Instant::now();
    while start.elapsed() < timeout {
        if pred() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("condition not reached in time");
}

#[tokio::test]
async fn child_completion_resumes_parent_once_with_the_result() {
    let fx = Fixture::new(20);
    let run = fx.dispatch("op_resume");
    wait_until(Duration::from_secs(5), || {
        fx.snapshot(&run.plan_run_id).nodes[0].state == "succeeded"
    })
    .await;
    wait_until(Duration::from_secs(5), || fx.resume_prompts().len() == 1).await;
    let prompt = &fx.resume_prompts()[0];
    assert!(prompt.contains("solo"));
    assert!(prompt.contains("Outcome: succeeded"));
    assert!(
        prompt.contains("Do not present a failed dependency or missing verification as success")
    );
    wait_until(Duration::from_secs(5), || {
        fx.storage
            .get_thread_snapshot(&fx.space_id, &fx.parent_thread_id)
            .unwrap()
            .messages
            .iter()
            .any(|m| m.role == "assistant" && !m.text.trim().is_empty())
    })
    .await;
    drain_parent_resumes(
        fx.storage.clone(),
        fx.hub.clone(),
        fx.runtime.clone(),
        &fx.space_id,
        Some(&fx.parent_thread_id),
    )
    .await;
    assert_eq!(fx.resume_prompts().len(), 1);
}

#[tokio::test]
async fn busy_parent_thread_delays_resume_until_the_active_run_finishes() {
    let fx = Fixture::new(20);
    let hash = payload_hash(&json!({ "text": "hold parent" }));
    let held = fx
        .storage
        .enqueue_send(
            &fx.space_id,
            "owner",
            "hold-parent",
            &fx.parent_thread_id,
            "hold parent",
            &hash,
        )
        .unwrap();
    let run = fx.dispatch("op_busy_resume");
    wait_until(Duration::from_secs(5), || {
        fx.snapshot(&run.plan_run_id).nodes[0].state == "succeeded"
    })
    .await;
    assert!(fx.resume_prompts().is_empty());
    assert_eq!(
        fx.storage
            .store()
            .list_unresumed_plan_notifications(Some(&fx.space_id), Some(&fx.parent_thread_id))
            .unwrap()
            .len(),
        1
    );
    fx.storage
        .record_run_finished(
            &fx.space_id,
            &fx.parent_thread_id,
            &held.ack.run_id,
            RunOutcome::Succeeded,
            None,
        )
        .unwrap();
    drain_parent_resumes(
        fx.storage.clone(),
        fx.hub.clone(),
        fx.runtime.clone(),
        &fx.space_id,
        Some(&fx.parent_thread_id),
    )
    .await;
    wait_until(Duration::from_secs(5), || fx.resume_prompts().len() == 1).await;
}
