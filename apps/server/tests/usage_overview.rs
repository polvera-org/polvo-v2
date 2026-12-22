mod support;

use std::sync::Arc;

use chrono::{DateTime, Datelike, Duration, Local, SecondsFormat, TimeZone, Utc};
use polvo::runtime::turn_output::TurnOutput;
use polvo::runtime::{FallbackRuntime, Runtime, RuntimeEvent, TurnRequest};
use polvo::storage::Storage;
use polvo::types::{RunError, RunId, RunOutcome, SpaceId, UsageRecord};
use sandcrab_agent::llm::Usage;
use serde_json::json;
use support::Fixture;
use tempfile::TempDir;
use tokio::sync::mpsc;

/// A response of `provider`. The tokens are input with the cache, output, cache read and cache written.
fn usage(
    space_id: &SpaceId,
    key: &str,
    provider: &str,
    tokens: [u64; 4],
    cost: Option<i64>,
    created_at: DateTime<Utc>,
) -> UsageRecord {
    let provenance = if cost.is_some() {
        "reported"
    } else {
        "unknown"
    };
    UsageRecord {
        dedupe_key: key.into(),
        space_id: space_id.clone(),
        agent_id: "polvo".into(),
        thread_id: "t1".into(),
        run_id: "r1".into(),
        provider: provider.into(),
        account_alias: "primary".into(),
        served_model: "model".into(),
        input_tokens: tokens[0],
        output_tokens: tokens[1],
        cache_read_tokens: tokens[2],
        cache_write_tokens: tokens[3],
        cost_nanousd: cost,
        cost_provenance: provenance.into(),
        created_at: created_at.to_rfc3339_opts(SecondsFormat::Millis, true),
    }
}

#[test]
fn overview_counts_tokens_once_and_only_those_of_the_space() {
    let tmp = TempDir::new().unwrap();
    let storage = Storage::open(&tmp.path().join("polvo.sqlite3")).unwrap();
    let (space, thread_id) = storage
        .upsert_dev_space("overview", "/tmp/project", "/tmp/ro")
        .unwrap();
    let (other, _) = storage
        .upsert_dev_space("other", "/tmp/other", "/tmp/ro")
        .unwrap();
    let now = Utc::now();
    let first = usage(
        &space.id,
        "1",
        "openrouter",
        [100, 40, 10, 5],
        Some(2_000_000_000),
        now,
    );
    assert!(storage.record_usage_deduped(&first).unwrap());
    assert!(!storage.record_usage_deduped(&first).unwrap());
    for record in [
        usage(&space.id, "2", "claude", [20, 5, 0, 0], None, now),
        usage(&other.id, "3", "subq", [999, 999, 0, 0], Some(9), now),
    ] {
        storage.record_usage_deduped(&record).unwrap();
    }
    let second_thread = storage
        .create_thread(&space.id, &"agent_overview_polvo".into(), "Second run")
        .unwrap();
    for (key, thread) in [("q1", &thread_id), ("q2", &second_thread.id)] {
        storage
            .enqueue_send(&space.id, "owner", &key.into(), thread, "text", key)
            .unwrap();
    }

    let summary = storage.get_space_usage_summary(&space.id).unwrap();
    assert_eq!(summary.month_new_input_tokens, 105);
    assert_eq!(summary.month_cache_tokens, 15);
    assert_eq!(summary.month_output_tokens, 45);
    assert_eq!(summary.month_reported_cost_nanousd, 2_000_000_000);
    assert_eq!(summary.active_runs, 2);

    let summary = storage.get_space_usage_summary(&other.id).unwrap();
    assert_eq!(summary.month_new_input_tokens, 999);
}

#[test]
fn overview_counts_only_what_happened_since_the_month_began() {
    let tmp = TempDir::new().unwrap();
    let storage = Storage::open(&tmp.path().join("polvo.sqlite3")).unwrap();
    let (space, _) = storage
        .upsert_dev_space("month", "/tmp/project", "/tmp/ro")
        .unwrap();
    let today = Local::now();
    let start = Local
        .with_ymd_and_hms(today.year(), today.month(), 1, 0, 0, 0)
        .unwrap()
        .with_timezone(&Utc);
    let last_month = start - Duration::milliseconds(1);
    for record in [
        usage(&space.id, "1", "subq", [10, 1, 4, 0], Some(7), last_month),
        usage(&space.id, "2", "openai", [10, 1, 4, 0], None, last_month),
        usage(&space.id, "3", "subq", [4, 2, 1, 0], Some(5), start),
    ] {
        storage.record_usage_deduped(&record).unwrap();
    }

    let summary = storage.get_space_usage_summary(&space.id).unwrap();
    assert_eq!(summary.month_new_input_tokens, 3);
    assert_eq!(summary.month_cache_tokens, 1);
    assert_eq!(summary.month_output_tokens, 2);
    assert_eq!(summary.month_reported_cost_nanousd, 5);
    assert!(summary.providers_without_cost.is_empty());
}

#[test]
fn only_a_pay_per_use_provider_can_leave_out_a_cost() {
    let tmp = TempDir::new().unwrap();
    let storage = Storage::open(&tmp.path().join("polvo.sqlite3")).unwrap();
    let (space, _) = storage
        .upsert_dev_space("costs", "/tmp/project", "/tmp/ro")
        .unwrap();
    for (key, provider, cost) in [
        ("1", "claude", None),
        ("2", "antigravity", None),
        ("3", "chatgpt_siwc", None),
        ("4", "opencode_go", None),
        ("5", "openrouter", Some(3)),
        ("6", "subq", None),
        ("7", "subq", None),
        ("8", "openai", None),
        ("9", "openai", Some(2)),
    ] {
        let record = usage(&space.id, key, provider, [1, 1, 0, 0], cost, Utc::now());
        storage.record_usage_deduped(&record).unwrap();
    }

    let summary = storage.get_space_usage_summary(&space.id).unwrap();
    assert_eq!(summary.providers_without_cost, ["openai", "subq"]);
    assert_eq!(summary.month_reported_cost_nanousd, 5);
}

/// Each attempt gets one paid answer. The first model then hits its limit, and the second one ends well.
struct PaidThenLimit;

#[async_trait::async_trait]
impl Runtime for PaidThenLimit {
    async fn run_turn(&self, req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>) {
        let first = req.model_override.as_deref() == Some("first-model");
        let usage = Usage {
            input_tokens: if first { 100 } else { 10 },
            cost_nanousd: Some(if first { 2_000_000_000 } else { 500_000_000 }),
            ..Usage::default()
        };
        TurnOutput::new(&req, "openrouter", "primary", &sink)
            .usage("model", &usage)
            .await;
        let (outcome, error) = if first {
            let error = RunError {
                code: "model_failed".into(),
                message: "usage_limit".into(),
            };
            (RunOutcome::Failed, Some(error))
        } else {
            (RunOutcome::Succeeded, None)
        };
        sink.send(RuntimeEvent::RunFinished { outcome, error })
            .await
            .unwrap();
    }

    async fn cancel(&self, _run_id: &RunId) {}
}

#[tokio::test]
async fn the_usage_of_a_failed_attempt_counts_with_that_of_the_next_one() {
    let fx = Fixture::new(0);
    let (status, answer) = fx
        .http(
            "PATCH",
            &format!("/api/v1/spaces/{}/agents/polvo", fx.space_id),
            Some(json!({
                "model": "first-model",
                "use_default_model": false,
                "fallbacks": [{ "harness": "crab", "model": "second-model" }],
            })),
        )
        .await;
    assert!(status.is_success(), "{answer}");
    let turn = TurnRequest {
        space_id: fx.space_id.clone(),
        agent_id: "polvo".into(),
        thread_id: fx.thread_id.clone(),
        run_id: "run".into(),
        ..Default::default()
    };
    let (sink, mut events) = mpsc::channel(64);
    FallbackRuntime::new(Arc::new(PaidThenLimit), fx.storage.clone())
        .run_turn(turn, sink)
        .await;
    while let Some(event) = events.recv().await {
        if let RuntimeEvent::UsageRecorded(record) = event {
            fx.storage.record_usage_deduped(&record).unwrap();
        }
    }

    let summary = fx.storage.get_space_usage_summary(&fx.space_id).unwrap();
    assert_eq!(summary.month_reported_cost_nanousd, 2_500_000_000);
}
