use chrono::{Datelike, Duration, Local, SecondsFormat, TimeZone, Utc};
use polvo::storage::Storage;
use polvo::types::UsageRecord;
use tempfile::TempDir;

#[allow(clippy::too_many_arguments)]
fn usage(
    space_id: &str,
    dedupe_key: &str,
    run_id: &str,
    model: &str,
    tokens: (u64, u64, u64, u64),
    cost: Option<i64>,
    provenance: &str,
    created_at: String,
) -> UsageRecord {
    UsageRecord {
        dedupe_key: dedupe_key.into(),
        space_id: space_id.into(),
        agent_id: "polvo".into(),
        thread_id: "t1".into(),
        run_id: run_id.into(),
        provider: "subq".into(),
        account_alias: "primary".into(),
        served_model: model.into(),
        input_tokens: tokens.0,
        output_tokens: tokens.1,
        cache_read_tokens: tokens.2,
        cache_write_tokens: tokens.3,
        cost_nanousd: cost,
        cost_provenance: provenance.into(),
        created_at,
    }
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

#[test]
fn overview_counts_cache_partial_cost_and_space_scope() {
    let tmp = TempDir::new().unwrap();
    let storage = Storage::open(&tmp.path().join("polvo.sqlite3")).unwrap();
    let (space, thread_id) = storage
        .upsert_dev_space("overview", "/tmp/project", "/tmp/ro")
        .unwrap();
    let (other, _) = storage
        .upsert_dev_space("other", "/tmp/other", "/tmp/ro")
        .unwrap();

    let first = usage(
        &space.id,
        "r1:resp:1",
        "r1",
        "subq",
        (100, 40, 10, 5),
        Some(2_000_000_000),
        "reported",
        now(),
    );
    assert!(storage.record_usage_deduped(&first).unwrap());
    assert!(!storage.record_usage_deduped(&first).unwrap());

    storage
        .record_usage_deduped(&usage(
            &space.id,
            "r1:resp:2",
            "r1",
            "unknown",
            (20, 5, 0, 0),
            None,
            "unknown",
            now(),
        ))
        .unwrap();
    storage
        .record_usage_deduped(&usage(
            &other.id,
            "other:resp:1",
            "r9",
            "subq",
            (999, 999, 0, 0),
            Some(9_000_000_000),
            "reported",
            now(),
        ))
        .unwrap();

    storage
        .upsert_provider_account(
            "chatgpt_siwc",
            "studio",
            "enc",
            Some(&space.id),
            2000,
            "USD",
            None,
        )
        .unwrap();

    let second_thread = storage
        .create_thread(&space.id, "agent_overview_polvo", "Second run")
        .unwrap();
    storage
        .enqueue_send(&space.id, "owner", "q1", &thread_id, "one", "h1")
        .unwrap();
    storage
        .enqueue_send(&space.id, "owner", "q2", &second_thread.id, "two", "h2")
        .unwrap();

    let summary = storage.get_space_usage_summary(&space.id).unwrap();
    assert_eq!(summary.total_input_tokens, 120);
    assert_eq!(summary.total_output_tokens, 45);
    assert_eq!(summary.total_cache_read_tokens, 10);
    assert_eq!(summary.total_cache_write_tokens, 5);
    assert_eq!(summary.total_reported_cost_nanousd, 2_000_000_000);
    assert_eq!(summary.month_reported_cost_nanousd, 2_000_000_000);
    assert_eq!(summary.monthly_subscription_cents, 2000);
    assert!(summary.cost_partial);
    assert_eq!(summary.active_runs, 2);
    assert!(!summary.as_of.is_empty());
    assert!(!summary.month_start.is_empty());
    assert!(!summary.timezone.is_empty());
    assert_eq!(
        storage
            .get_space_usage_summary(&other.id)
            .unwrap()
            .monthly_subscription_cents,
        0
    );
    assert_eq!(
        storage
            .get_space_usage_summary(&other.id)
            .unwrap()
            .total_input_tokens,
        999
    );
}

#[test]
fn overview_month_window_excludes_previous_local_month() {
    let tmp = TempDir::new().unwrap();
    let storage = Storage::open(&tmp.path().join("polvo.sqlite3")).unwrap();
    let (space, _) = storage
        .upsert_dev_space("month", "/tmp/project", "/tmp/ro")
        .unwrap();

    let start_naive = Local::now()
        .date_naive()
        .with_day(1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap();
    let month_start = Local
        .from_local_datetime(&start_naive)
        .single()
        .unwrap()
        .with_timezone(&Utc);
    let before = (month_start - Duration::minutes(1)).to_rfc3339_opts(SecondsFormat::Millis, true);
    let after = (month_start + Duration::minutes(1)).to_rfc3339_opts(SecondsFormat::Millis, true);

    storage
        .record_usage_deduped(&usage(
            &space.id,
            "prev:resp:1",
            "r-prev",
            "subq",
            (10, 1, 0, 0),
            Some(1_000_000_000),
            "reported",
            before,
        ))
        .unwrap();
    storage
        .record_usage_deduped(&usage(
            &space.id,
            "curr:resp:1",
            "r-curr",
            "subq",
            (4, 1, 0, 0),
            Some(500_000_000),
            "reported",
            after,
        ))
        .unwrap();

    let summary = storage.get_space_usage_summary(&space.id).unwrap();
    assert_eq!(summary.total_reported_cost_nanousd, 1_500_000_000);
    assert_eq!(summary.month_reported_cost_nanousd, 500_000_000);
    assert_eq!(summary.total_input_tokens, 14);
}
