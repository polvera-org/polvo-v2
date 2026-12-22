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

/// A response of `provider` in the run `run`.
fn usage(
    space_id: &SpaceId,
    key: &str,
    provider: &str,
    run: &str,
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
        run_id: run.into(),
        provider: provider.into(),
        account_alias: "primary".into(),
        served_model: "model".into(),
        input_tokens: 1,
        output_tokens: 1,
        cache_read_tokens: 0,
        cache_write_tokens: 0,
        cost_nanousd: cost,
        cost_provenance: provenance.into(),
        created_at: created_at.to_rfc3339_opts(SecondsFormat::Millis, true),
    }
}

/// Each account that answered: its provider, turns, cost and turns without a cost.
fn accounts(storage: &Storage, space_id: &SpaceId) -> Vec<(String, u64, Option<i64>, u64)> {
    let summary = storage.get_space_usage_summary(space_id).unwrap();
    let rows = summary.accounts.into_iter();
    rows.map(|a| (a.provider, a.turns, a.cost_nanousd, a.turns_without_cost))
        .collect()
}

#[test]
fn an_account_counts_each_turn_once_and_only_those_of_the_space() {
    let tmp = TempDir::new().unwrap();
    let storage = Storage::open(&tmp.path().join("polvo.sqlite3")).unwrap();
    let (space, _) = storage
        .upsert_dev_space("overview", "/tmp/project", "/tmp/ro")
        .unwrap();
    let (other, _) = storage
        .upsert_dev_space("other", "/tmp/other", "/tmp/ro")
        .unwrap();
    let now = Utc::now();
    let first = usage(&space.id, "1", "openrouter", "r1", Some(2_000_000_000), now);
    assert!(storage.record_usage_deduped(&first).unwrap());
    assert!(!storage.record_usage_deduped(&first).unwrap());
    for record in [
        usage(&space.id, "2", "openrouter", "r1", Some(5), now),
        usage(&space.id, "3", "openrouter", "r2", None, now),
        usage(&space.id, "4", "claude", "r1", None, now),
        usage(&space.id, "5", "claude", "r1", None, now),
        usage(&other.id, "6", "subq", "r3", Some(9), now),
        // The other space also used an account of this one.
        usage(&other.id, "7", "openrouter", "r3", Some(4), now),
    ] {
        storage.record_usage_deduped(&record).unwrap();
    }

    assert_eq!(
        accounts(&storage, &space.id),
        [
            ("claude".into(), 1, None, 1),
            ("openrouter".into(), 2, Some(2_000_000_005), 1),
        ]
    );
    assert_eq!(
        accounts(&storage, &other.id),
        [
            ("openrouter".into(), 1, Some(4), 0),
            ("subq".into(), 1, Some(9), 0),
        ]
    );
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
        usage(&space.id, "1", "subq", "r1", Some(7), last_month),
        usage(&space.id, "2", "openai", "r1", None, last_month),
        usage(&space.id, "3", "subq", "r2", Some(5), start),
    ] {
        storage.record_usage_deduped(&record).unwrap();
    }

    assert_eq!(
        accounts(&storage, &space.id),
        [("subq".into(), 1, Some(5), 0)]
    );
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

    assert_eq!(
        accounts(&fx.storage, &fx.space_id),
        [("openrouter".into(), 1, Some(2_500_000_000), 0)]
    );
}
