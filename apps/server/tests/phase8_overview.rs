use polvo::storage::Storage;
use polvo::types::UsageRecord;
use tempfile::TempDir;

#[test]
fn overview_counts_cache_partial_cost_and_space_scope() {
    let tmp = TempDir::new().unwrap();
    let storage = Storage::open(&tmp.path().join("polvo.sqlite3")).unwrap();
    let (space, _) = storage
        .upsert_dev_space("overview", "/tmp/project", "/tmp/ro")
        .unwrap();
    let (other, _) = storage
        .upsert_dev_space("other", "/tmp/other", "/tmp/ro")
        .unwrap();

    storage
        .record_usage_deduped(&UsageRecord {
            dedupe_key: "r1:resp:1".into(),
            space_id: space.id.clone(),
            agent_id: "polvo".into(),
            thread_id: "t1".into(),
            run_id: "r1".into(),
            provider: "subq".into(),
            account_alias: "primary".into(),
            served_model: "subq".into(),
            input_tokens: 100,
            output_tokens: 40,
            cache_read_tokens: 10,
            cache_write_tokens: 5,
            cost_nanousd: Some(2_000_000_000),
            cost_provenance: "reported".into(),
            created_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        })
        .unwrap();
    storage
        .record_usage_deduped(&UsageRecord {
            dedupe_key: "r1:resp:2".into(),
            space_id: space.id.clone(),
            agent_id: "polvo".into(),
            thread_id: "t1".into(),
            run_id: "r1".into(),
            provider: "subq".into(),
            account_alias: "primary".into(),
            served_model: "unknown".into(),
            input_tokens: 20,
            output_tokens: 5,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
            cost_nanousd: None,
            cost_provenance: "unknown".into(),
            created_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        })
        .unwrap();
    storage
        .record_usage_deduped(&UsageRecord {
            dedupe_key: "other:resp:1".into(),
            space_id: other.id.clone(),
            agent_id: "polvo".into(),
            thread_id: "t9".into(),
            run_id: "r9".into(),
            provider: "subq".into(),
            account_alias: "primary".into(),
            served_model: "subq".into(),
            input_tokens: 999,
            output_tokens: 999,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
            cost_nanousd: Some(9_000_000_000),
            cost_provenance: "reported".into(),
            created_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        })
        .unwrap();

    let summary = storage.get_space_usage_summary(&space.id).unwrap();
    assert_eq!(summary.total_input_tokens, 120);
    assert_eq!(summary.total_output_tokens, 45);
    assert_eq!(summary.total_cache_read_tokens, 10);
    assert_eq!(summary.total_cache_write_tokens, 5);
    assert_eq!(summary.total_reported_cost_nanousd, 2_000_000_000);
    assert!(summary.cost_partial);
    assert!(!summary.as_of.is_empty());
    assert!(!summary.month_start.is_empty());
    assert_eq!(
        storage
            .get_space_usage_summary(&other.id)
            .unwrap()
            .total_input_tokens,
        999
    );
}
