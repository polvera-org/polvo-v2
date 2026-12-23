use std::path::{Path, PathBuf};

use polvo::storage::Storage;
use polvo::types::UsageRecord;

#[test]
fn a_fresh_database_keeps_spaces_sessions_accounts_and_usage() {
    let storage = Storage::open_in_memory().unwrap();

    let (space, thread_id) = storage.upsert_dev_space("abs", "/tmp/p", "/tmp/r").unwrap();
    assert_eq!(storage.list_spaces().unwrap().len(), 1);

    let later = chrono::Utc::now() + chrono::Duration::days(1);
    storage
        .create_auth_session("hash_1", "local", later)
        .unwrap();
    assert_eq!(
        storage.lookup_auth_session("hash_1").unwrap().as_deref(),
        Some("local")
    );
    let earlier = chrono::Utc::now() - chrono::Duration::seconds(1);
    storage
        .create_auth_session("hash_2", "local", earlier)
        .unwrap();
    assert_eq!(storage.lookup_auth_session("hash_2").unwrap(), None);

    let snap = storage.get_thread_snapshot(&space.id, &thread_id).unwrap();
    assert_eq!(snap.thread.id, thread_id);

    let acct = storage
        .upsert_provider_account(
            "subq",
            "primary",
            "enc_blob",
            Some(&space.id),
            2000,
            "USD",
            None,
        )
        .unwrap();
    assert_eq!(acct.alias, "primary");
    assert_eq!(storage.list_provider_accounts().unwrap().len(), 1);

    let rec = UsageRecord {
        dedupe_key: "r1:resp:1".to_string(),
        space_id: space.id.clone(),
        agent_id: "polvo".into(),
        thread_id,
        run_id: "r1".into(),
        provider: "subq".to_string(),
        account_alias: "primary".to_string(),
        served_model: "subq-savant-latest".to_string(),
        input_tokens: 100,
        output_tokens: 50,
        cache_read_tokens: 0,
        cache_write_tokens: 0,
        cost_nanousd: Some(1234),
        cost_provenance: "reported".to_string(),
        created_at: chrono::Utc::now().to_rfc3339(),
    };
    assert!(storage.record_usage_deduped(&rec).unwrap());
    assert!(!storage.record_usage_deduped(&rec).unwrap());
    let summary = storage.get_space_usage_summary(&space.id).unwrap();
    assert_eq!(summary.accounts.len(), 1);
    assert_eq!(summary.accounts[0].cost_nanousd, Some(1234));
}

#[test]
fn rusqlite_is_confined_to_sqlite_backend_and_disposable_wiki_index() {
    let src_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut offenders = Vec::new();
    visit_rs_files(&src_root, &src_root, &mut offenders);
    assert!(
        offenders.is_empty(),
        "rusqlite must stay confined to src/storage/sqlite/ and src/wiki/index.rs, found in: {offenders:?}"
    );
}

#[test]
fn every_server_source_file_respects_500_line_ceiling() {
    let src_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut oversized = Vec::new();
    check_line_limit(&src_root, &src_root, 500, &mut oversized);
    assert!(
        oversized.is_empty(),
        "Source files exceeding 500 lines must be decomposed by domain: {oversized:?}"
    );
}

fn check_line_limit(root: &Path, dir: &Path, max_lines: usize, oversized: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.is_dir() {
            check_line_limit(root, &path, max_lines, oversized);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let count = std::fs::read_to_string(&path).unwrap().lines().count();
            if count > max_lines {
                oversized.push(format!("{rel} ({count} lines)"));
            }
        }
    }
}

fn visit_rs_files(root: &Path, dir: &Path, offenders: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.is_dir() {
            visit_rs_files(root, &path, offenders);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if rel.starts_with("storage/sqlite/") || rel == "wiki/index.rs" {
                continue;
            }
            let contents = std::fs::read_to_string(&path).unwrap();
            let has_code_ref = contents.lines().any(|line| {
                let trimmed = line.trim_start();
                !trimmed.starts_with("//") && trimmed.contains("rusqlite")
            });
            if has_code_ref {
                offenders.push(rel);
            }
        }
    }
}
